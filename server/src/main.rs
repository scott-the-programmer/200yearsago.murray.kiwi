use anyhow::Result;
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, Datelike, TimeZone, Utc};
use chrono_tz::Pacific::Auckland;
use paper::{Edition, Issue};
use std::{
    env, io,
    path::{Path, PathBuf},
};
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};

async fn edition(dir: &Path, now: DateTime<Utc>) -> Result<Edition> {
    let day = now.with_timezone(&Auckland).date_naive();
    let tomorrow = Auckland
        .from_local_datetime(&day.succ_opt().unwrap().and_hms_opt(0, 0, 0).unwrap())
        .single()
        .unwrap();
    let date = day.with_year(day.year() - 200);
    let mut articles = vec![];
    if let Some(date) = date {
        match tokio::fs::read(dir.join(format!("{date}.json"))).await {
            Ok(bytes) => {
                let issue: Issue = serde_json::from_slice(&bytes)?;
                anyhow::ensure!(issue.valid_for(date), "invalid issue for {date}");
                articles = issue.articles;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(Edition {
        date,
        refresh_in: (tomorrow.timestamp() - now.timestamp()) as u32 + 1,
        articles,
    })
}

async fn today(State(dir): State<PathBuf>) -> Response {
    let mut response = match edition(&dir, Utc::now()).await {
        Ok(result) => Json(result).into_response(),
        Err(error) => {
            eprintln!("Reading the current edition failed: {error}");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[tokio::main]
async fn main() -> Result<()> {
    let dir = PathBuf::from(env::var_os("PAPER_DATA").unwrap_or_else(|| "/data".into()));
    anyhow::ensure!(dir.is_dir(), "Missing edition directory {}", dir.display());
    let app = Router::new()
        .route("/api/today", get(today))
        .route("/healthz", get(|| async {"ok"}))
        .fallback_service(ServeDir::new("public"))
        .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS,HeaderValue::from_static("nosniff")))
        .layer(SetResponseHeaderLayer::overriding(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'")))
        .with_state(dir);
    let listener = tokio::net::TcpListener::bind(
        env::var("PAPER_BIND").unwrap_or_else(|_| "127.0.0.1:8200".into()),
    )
    .await?;
    println!("Listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[tokio::test]
    async fn auckland_midnight_and_leap_days() {
        for (utc, expected) in [
            ("2026-12-13T10:59:59Z", Some("1826-12-13")),
            ("2026-12-13T11:00:00Z", Some("1826-12-14")),
            ("2028-02-29T00:00:00Z", Some("1828-02-29")),
            ("2000-02-29T00:00:00Z", None),
        ] {
            let result = edition(Path::new("missing"), utc.parse().unwrap())
                .await
                .unwrap();
            assert_eq!(
                result.date,
                expected.map(|s| s.parse::<NaiveDate>().unwrap())
            );
            assert!(result.articles.is_empty());
        }
    }

    #[tokio::test]
    async fn refresh_follows_dst() {
        for (month, day, hours) in [(4, 5, 25), (9, 27, 23)] {
            let now = Auckland
                .with_ymd_and_hms(2026, month, day, 0, 0, 0)
                .unwrap();
            assert_eq!(
                edition(Path::new("missing"), now.to_utc())
                    .await
                    .unwrap()
                    .refresh_in,
                hours * 3600 + 1
            );
        }
    }

    #[tokio::test]
    async fn rejects_mismatched_issues() {
        let dir = tempfile::tempdir().unwrap();
        let now = "2026-12-14T00:00:00Z".parse().unwrap();
        let path = dir.path().join("1826-12-14.json");
        std::fs::write(&path, r#"{"date":"1826-12-15","articles":[]}"#).unwrap();
        assert!(edition(dir.path(), now).await.is_err());
        std::fs::write(&path, "{").unwrap();
        assert!(edition(dir.path(), now).await.is_err());
    }
}
