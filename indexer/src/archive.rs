//! Archive adapters run on the operator's machine, outside the web service.
use crate::historical;
use anyhow::{Context, Result, ensure};
use chrono::{Datelike, NaiveDate};
use paper::{Article, Issue};
use parquet::{
    file::reader::{FileReader, SerializedFileReader},
    record::{Field, Row},
    schema::types::Type,
};
use regex::Regex;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::NamedTempFile;

type Desk = BTreeMap<String, Vec<Article>>;

pub fn fetch(start: NaiveDate, n: u64, out: &Path) -> Result<()> {
    ensure!(n > 0, "expected a positive number of days");
    fs::create_dir_all(out)?;
    let mut days = Desk::new();
    let mut years = BTreeSet::new();
    for i in 0..n {
        let day = historical(start, i)?;
        if !out.join(format!("{day}.json")).exists() {
            days.insert(day.to_string(), vec![]);
            years.insert(day.year());
        }
    }
    if days.is_empty() {
        return Ok(());
    }
    let tmp = tempfile::tempdir()?;
    let cache = std::env::var_os("PAPER_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| tmp.path().into());
    fs::create_dir_all(&cache)?;
    // A missing source should not hide available papers from another country.
    let report = |name: &str, result: Result<()>| {
        if let Err(e) = result {
            eprintln!("{name}: {e:#}")
        }
    };
    for &year in &years {
        report("American Stories", america(&cache, year, &mut days));
        report("Internet Archive", india(&cache, year, &mut days));
        report("eGGSA", cape(&cache, year, &mut days));
    }
    if years.iter().any(|y| (1827..=1831).contains(y)) {
        report("Singapore", singapore(&cache, &mut days));
    }
    report("Madrid", europe(&cache, None, &mut days));
    for decade in years.iter().map(|y| y / 10 * 10).collect::<BTreeSet<_>>() {
        report("Europeana", europe(&cache, Some(decade), &mut days));
    }
    for (day, candidates) in days {
        let issue = Issue {
            date: day.parse()?,
            articles: select(candidates),
        };
        if issue.articles.is_empty() {
            eprintln!("No matches for {day}");
            continue;
        }
        ensure!(issue.valid_for(issue.date), "Invalid edition {day}");
        let file = NamedTempFile::new_in(out)?;
        serde_json::to_writer_pretty(file.as_file(), &issue)?;
        file.persist_noclobber(out.join(format!("{day}.json")))?;
    }
    Ok(())
}

fn download(cache: &Path, name: &str, url: &str) -> Result<PathBuf> {
    let dest = cache.join(name);
    if !dest.exists() {
        ensure!(url.starts_with("https://"), "Expected HTTPS");
        eprintln!("Downloading {name}");
        let tmp = NamedTempFile::new_in(cache)?;
        let status = Command::new("curl")
            .args([
                "--proto",
                "=https",
                "--retry",
                "2",
                "--connect-timeout",
                "20",
                "--max-time",
                "600",
                "-fsSL",
                "-o",
            ])
            .arg(tmp.path())
            .arg(url)
            .status()?;
        ensure!(
            status.success() && tmp.as_file().metadata()?.len() > 0,
            "Download failed: {name}"
        );
        tmp.persist(&dest)?;
    }
    Ok(dest)
}

fn clean(text: &str) -> String {
    text.replace("-\n", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn score(text: &str) -> usize {
    let mut good = 0;
    let mut total = 0;
    for word in text.split_whitespace() {
        total += 1;
        let word = word.trim_matches(['.', ',', ';', ':', '-', '!', '?', '“', '”', '(', ')']);
        if word.len() > 1
            && word.chars().all(char::is_alphabetic)
            && !word.chars().skip(1).any(char::is_uppercase)
        {
            good += 1
        }
    }
    (good * 100) / total.max(1) + usize::from(text.ends_with(['.', '!', '?'])) * 3
}

fn select(mut items: Vec<Article>) -> Vec<Article> {
    items.sort_by_cached_key(|a| {
        std::cmp::Reverse(score(&a.text) + if a.lang == "en" { 5 } else { 0 })
    });
    let mut chosen: Vec<Article> = vec![];
    for pass in 0..3 {
        for a in &items {
            if chosen.iter().any(|b| {
                a.title == b.title
                    || a.text == b.text
                    || (pass == 0 && a.country == b.country)
                    || (pass == 1 && a.paper == b.paper)
            }) {
                continue;
            }
            chosen.push(a.clone());
            if chosen.len() == 8 {
                return chosen;
            }
        }
    }
    chosen
}

fn headline(text: &str, heading: &str) -> String {
    let start = text.chars().take(330).collect::<String>().to_lowercase();
    for (needle, title) in [
        ("schooner", "Shipping Intelligence"),
        ("vessel", "At Sea"),
        ("senate", "In the Senate"),
        ("congress", "In Congress"),
        ("theatre", "At the Theatre"),
        ("cotton", "The Cotton Trade"),
        ("college", "On Education"),
        ("auction", "Public Auction"),
        ("market", "Market Reports"),
        ("london", "From London"),
        ("letter", "Correspondence"),
        ("court", "From the Courts"),
    ] {
        if start.contains(needle) {
            return title.into();
        }
    }
    if (6..48).contains(&heading.len()) && heading.chars().all(|c| c.is_alphabetic() || c == ' ') {
        return heading.to_owned();
    }
    "News in Brief".into()
}

fn america(cache: &Path, year: i32, days: &mut Desk) -> Result<()> {
    let path = download(
        cache,
        &format!("{year}.tar.gz"),
        &format!(
            "https://huggingface.co/datasets/dell-research-harvard/AmericanStories/resolve/main/faro_{year}.tar.gz"
        ),
    )?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(File::open(path)?));
    for file in archive.entries()? {
        let file = file?;
        let stem = file
            .path()?
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let parts = stem.split('_').collect::<Vec<_>>();
        if parts.len() < 6 {
            continue;
        }
        let Some(items) = days.get_mut(parts[0]) else {
            continue;
        };
        let Some(page) = parts[1]
            .strip_prefix('p')
            .and_then(|v| v.parse::<u16>().ok())
        else {
            continue;
        };
        let Some(ed) = parts[parts.len() - 2]
            .get(8..)
            .and_then(|v| v.parse::<u16>().ok())
        else {
            continue;
        };
        let data: Value = serde_json::from_reader(file)?;
        let Some(label) = data["lccn"]["title"].as_str() else {
            continue;
        };
        let title = label
            .split(['[', '('])
            .next()
            .unwrap()
            .trim_end_matches([' ', '.']);
        let city = label
            .split_once('(')
            .and_then(|(_, s)| s.split([',', ')', '[']).next())
            .unwrap_or("United States")
            .trim();
        let url = format!(
            "https://www.loc.gov/resource/{}/{}/ed-{ed}/?sp={page}",
            parts[2], parts[0]
        );
        for item in data["full articles"].as_array().into_iter().flatten() {
            let text = clean(item["article"].as_str().unwrap_or_default());
            if !(260..=3800).contains(&text.len())
                || !text.starts_with(char::is_uppercase)
                || score(&text) < 72
            {
                continue;
            }
            let heading = clean(item["headline"].as_str().unwrap_or_default());
            items.push(Article {
                title: headline(&text, &heading),
                text,
                place: city.into(),
                country: "United States".into(),
                paper: title.into(),
                url: url.clone(),
                kind: "Automatic transcription".into(),
                lang: "en".into(),
            });
        }
    }
    Ok(())
}

fn column<'a>(row: &'a Row, name: &str) -> &'a str {
    row.get_column_iter()
        .find_map(|(k, v)| match v {
            Field::Str(s) if k == name => Some(s.as_str()),
            _ => None,
        })
        .unwrap_or("")
}
fn excerpts(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut current = String::new();
    for sentence in text.split_inclusive(['.', '?', '!']) {
        if sentence.len() > 1600 {
            current.clear();
            continue;
        }
        current.push_str(sentence);
        if current.len() >= 380 {
            out.push(clean(&current));
            current.clear();
        }
    }
    out.sort_by_cached_key(|s| std::cmp::Reverse(score(s)));
    out
}

fn europe(cache: &Path, decade: Option<i32>, days: &mut Desk) -> Result<()> {
    let path = if let Some(d) = decade {
        download(
            cache,
            &format!("europe-{d}.parquet"),
            &format!(
                "https://huggingface.co/datasets/biglam/europeana_newspapers/resolve/main/data/de-{d}.parquet"
            ),
        )?
    } else {
        download(
            cache,
            "madrid.parquet",
            "https://huggingface.co/datasets/PleIAs/Spanish-PD-Newspapers/resolve/main/1575-6041-diario-de-avisos-de-madrid.parquet",
        )?
    };
    let reader = SerializedFileReader::new(File::open(path)?)?;
    let root = reader.metadata().file_metadata().schema();
    let fields = root
        .get_fields()
        .iter()
        .filter(|f| {
            matches!(
                f.name(),
                "date" | "title" | "issue_uri" | "text" | "start_date"
            )
        })
        .cloned()
        .collect();
    let projection = Type::group_type_builder(root.name())
        .with_fields(fields)
        .build()?;
    for row in reader.get_row_iter(Some(projection))? {
        let row = row?;
        let date = column(
            &row,
            if decade.is_some() {
                "date"
            } else {
                "start_date"
            },
        );
        let Some(items) = days.get_mut(date) else {
            continue;
        };
        let text = column(&row, "text");
        if decade.is_none() {
            for (body, title) in excerpts(text).into_iter().zip([
                "Notices from Madrid",
                "In the Spanish Capital",
                "From the Madrid Daily",
            ]) {
                items.push(Article{title:title.into(),text:body,place:"Madrid".into(),country:"Spain".into(),paper:"Diario de Avisos de Madrid".into(),
                    url:"https://bibliotecavirtualmadrid.comunidad.madrid/bvmadrid_publicacion/es/bib/551.do".into(),kind:"Spanish · OCR excerpt".into(),lang:"es".into()})
            }
        } else {
            let (place, country, paper, title) = match column(&row, "title") {
                "Börsen" => ("Hamburg", "Germany", "Börsen-Halle", "Hamburg Dispatches"),
                "Wiener Zeitung" => (
                    "Vienna",
                    "Austria",
                    "Wiener Zeitung",
                    "From the Vienna Gazette",
                ),
                "Bregenzer Wochenblatt" => (
                    "Bregenz",
                    "Austria",
                    "Bregenzer Wochenblatt",
                    "The Bregenz Weekly",
                ),
                "Feldkircher Wochenblatt" => (
                    "Feldkirch",
                    "Austria",
                    "Feldkircher Wochenblatt",
                    "News from Feldkirch",
                ),
                _ => continue,
            };
            let url = column(&row, "issue_uri");
            if !url.starts_with("https://www.europeana.eu/") {
                continue;
            }
            if let Some(body) = excerpts(text).into_iter().next() {
                items.push(Article {
                    title: title.into(),
                    text: body,
                    place: place.into(),
                    country: country.into(),
                    paper: paper.into(),
                    url: url.into(),
                    kind: "German · OCR excerpt".into(),
                    lang: "de".into(),
                })
            }
        }
    }
    Ok(())
}
fn india(cache: &Path, year: i32, days: &mut Desk) -> Result<()> {
    let path = download(
        cache,
        &format!("india-{year}.json"),
        &format!(
            "https://archive.org/advancedsearch.php?q=title%3A%28%22Bombay+Gazette%22+OR+%22Bombay+Courier%22%29+AND+year%3A{year}&fl%5B%5D=identifier%2Ctitle%2Cdate&rows=500&output=json"
        ),
    )?;
    let results: Value = serde_json::from_reader(File::open(path)?)?;
    for issue in results["response"]["docs"]
        .as_array()
        .context("Missing archive results")?
    {
        let day = issue["date"]
            .as_str()
            .unwrap_or("")
            .split('T')
            .next()
            .unwrap();
        let Some(items) = days.get_mut(day) else {
            continue;
        };
        let id = issue["identifier"].as_str().unwrap_or("");
        let Some(number) = id
            .strip_prefix("india.history.resource.")
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        let name = format!("{number}_djvu.txt");
        let path = download(
            cache,
            &name,
            &format!("https://archive.org/download/{id}/{name}"),
        )?;
        let body = fs::read_to_string(path)?;
        let best = body
            .split("\n\n")
            .map(clean)
            .filter(|s| (250..1800).contains(&s.len()) && s.starts_with(char::is_uppercase))
            .max_by_key(|s| score(s));
        if let Some(text) = best.filter(|s| score(s) > 72) {
            let paper = issue["title"]
                .as_str()
                .context("Missing title")?
                .split(',')
                .next()
                .unwrap();
            items.push(Article {
                title: "From the Bombay Press".into(),
                text,
                place: "Bombay".into(),
                country: "India".into(),
                paper: paper.into(),
                url: format!("https://archive.org/details/{id}"),
                kind: "Automatic transcription · Extract".into(),
                lang: "en".into(),
            });
        }
    }
    Ok(())
}

fn singapore(cache: &Path, days: &mut Desk) -> Result<()> {
    let file = cache.join("sg.csv");
    if !file.exists() {
        let api = "https://api-open.data.gov.sg/v1/public/api/datasets/d_0d77d715e4db728f806bd01f7ba0371a/poll-download";
        let response = Command::new("curl")
            .args(["-fsSL", "--max-time", "40", api])
            .output()?;
        let result: Value = serde_json::from_slice(&response.stdout)?;
        download(
            cache,
            "sg.csv",
            result["data"]["url"]
                .as_str()
                .context("Missing download URL")?,
        )?;
    }
    for record in csv::Reader::from_path(file)?.records() {
        let r = record?;
        if r.len() < 9 || r[7].contains("Advertisement") || &r[7] == "Masthead" || r[8].len() < 140
        {
            continue;
        }
        let day = NaiveDate::parse_from_str(&r[2], "%d %B %Y")?;
        if let Some(items) = days.get_mut(&day.to_string()) {
            items.push(Article {
                title: r[7].trim_end_matches('.').into(),
                place: "Singapore".into(),
                country: "Singapore".into(),
                paper: r[0].into(),
                text: format!("{}…", clean(&r[8])),
                url: format!(
                    "https://eresources.nlb.gov.sg/newspapers/digitised/article/{}",
                    &r[6]
                ),
                kind: "National Library Board · OCR excerpt".into(),
                lang: "en".into(),
            });
        }
    }
    Ok(())
}

fn cape(cache: &Path, year: i32, days: &mut Desk) -> Result<()> {
    let base = "https://www.newspapers.eggsa.org/index.php/cape-of-good-hope-government-gazette";
    let listing = fs::read_to_string(download(cache, "cape.html", base)?)?;
    let paths = Regex::new(&format!(
        r"cape-of-good-hope-government-gazette-{year}-[1-4]-[a-z-]+"
    ))?;
    let paras = Regex::new(r"(?s)<(?:p|h3)\b[^>]*>(.*?)</(?:p|h3)>")?;
    let tags = Regex::new("<[^>]+>")?;
    let heading = Regex::new(r"^Friday,? (\w+) (\d+)\w*,? (\d{4})")?;
    for name in paths
        .find_iter(&listing)
        .map(|m| m.as_str())
        .collect::<BTreeSet<_>>()
    {
        let url = format!("{base}/{name}");
        let body = fs::read_to_string(download(cache, &format!("{name}.html"), &url)?)?;
        let mut date = None;
        for cap in paras.captures_iter(&body) {
            let text = clean(
                &tags
                    .replace_all(&cap[1].replace("<br />", " "), "")
                    .replace("&nbsp;", " ")
                    .replace("&amp;", "&"),
            );
            if let Some(fields) = heading.captures(&text) {
                date = NaiveDate::parse_from_str(
                    &format!("{} {} {}", &fields[1], &fields[2], &fields[3]),
                    "%B %d %Y",
                )
                .ok();
            } else if text.len() > 150
                && ["Arrival", "Sailed", "Departure"]
                    .iter()
                    .any(|s| text.starts_with(s))
                && let Some(d) = date.take()
                && let Some(items) = days.get_mut(&d.to_string())
            {
                items.push(Article {
                    title: "Shipping at the Cape".into(),
                    text: text.chars().take(1800).collect(),
                    place: "Cape Town".into(),
                    country: "South Africa".into(),
                    paper: "Cape of Good Hope Government Gazette".into(),
                    url: url.clone(),
                    kind: "eGGSA · Shipping extract".into(),
                    lang: "en".into(),
                });
            }
        }
    }
    Ok(())
}
