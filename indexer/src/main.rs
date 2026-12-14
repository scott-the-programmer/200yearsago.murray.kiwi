mod archive;
use anyhow::{Context, Result, ensure};
use chrono::{Datelike, Days, NaiveDate, Utc};
use chrono_tz::Pacific::Auckland;
use paper::Issue;
use std::{env, fs, path::Path};

fn historical(start: NaiveDate, offset: u64) -> Result<NaiveDate> {
    let day = start
        .checked_add_days(Days::new(offset))
        .context("day out of range")?;
    day.with_year(day.year() - 200)
        .context("no corresponding date 200 years earlier")
}

fn check(dir: &Path, start: NaiveDate, n: u64) -> Result<()> {
    ensure!(n > 0, "expected a positive number of days");
    for i in 0..n {
        let date = historical(start, i)?;
        let path = dir.join(format!("{date}.json"));
        let issue: Issue =
            serde_json::from_slice(&fs::read(&path).with_context(|| path.display().to_string())?)?;
        ensure!(issue.valid_for(date), "invalid issue for {date}");
        println!("{date}  {} articles", issue.articles.len());
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().collect();
    ensure!(
        (4..=5).contains(&args.len()),
        "indexer fetch|check DAYS DIRECTORY [START]"
    );
    let n = args[2].parse()?;
    let dir = Path::new(&args[3]);
    let start = args
        .get(4)
        .map(|s| s.parse())
        .transpose()?
        .unwrap_or_else(|| Utc::now().with_timezone(&Auckland).date_naive());
    if args[1] == "fetch" {
        archive::fetch(start, n, dir)?;
    } else {
        ensure!(args[1] == "check", "unknown command");
    }
    check(dir, start, n)
}

#[test]
fn next_days_cross_years() {
    let first = "2026-12-31".parse().unwrap();
    assert_eq!(historical(first, 0).unwrap().to_string(), "1826-12-31");
    assert_eq!(historical(first, 1).unwrap().to_string(), "1827-01-01");
}

#[test]
fn existing_files_are_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("1826-12-14.json");
    fs::write(&path, "incomplete").unwrap();
    let start = "2026-12-14".parse().unwrap();
    archive::fetch(start, 1, dir.path()).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "incomplete");
    assert!(check(dir.path(), start, 1).is_err());
    assert!(check(dir.path(), start, 0).is_err());
}

#[test]
fn validates_only_requested_dates() {
    let dir = tempfile::tempdir().unwrap();
    let start = "2026-12-14".parse().unwrap();
    let path = dir.path().join("1826-12-14.json");
    let mut issue = Issue {
        date: historical(start, 0).unwrap(),
        articles: vec![paper::Article {
            title: "Test".into(),
            text: "Sample".into(),
            place: "Test".into(),
            country: "Test".into(),
            paper: "Test".into(),
            url: "https://example.org/".into(),
            kind: "Test".into(),
            lang: "en".into(),
        }],
    };
    fs::write(&path, serde_json::to_vec(&issue).unwrap()).unwrap();
    assert!(check(dir.path(), start, 1).is_ok());
    assert!(check(dir.path(), start, 2).is_err());
    issue.date = historical(start, 1).unwrap();
    fs::write(&path, serde_json::to_vec(&issue).unwrap()).unwrap();
    assert!(check(dir.path(), start, 1).is_err());
}
