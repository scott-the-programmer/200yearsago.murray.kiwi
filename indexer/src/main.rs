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
        "indexer check DAYS DIRECTORY [START]"
    );
    let n = args[2].parse()?;
    let dir = Path::new(&args[3]);
    let start = args
        .get(4)
        .map(|s| s.parse())
        .transpose()?
        .unwrap_or_else(|| Utc::now().with_timezone(&Auckland).date_naive());
    ensure!(args[1] == "check", "unknown command");
    check(dir, start, n)
}

#[test]
fn next_days_cross_years() {
    let first = "2026-12-31".parse().unwrap();
    assert_eq!(historical(first, 0).unwrap().to_string(), "1826-12-31");
    assert_eq!(historical(first, 1).unwrap().to_string(), "1827-01-01");
}
