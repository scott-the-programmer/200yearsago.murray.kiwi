use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Article {
    pub title: String,
    pub text: String,
    pub place: String,
    pub country: String,
    pub paper: String,
    pub url: String,
    pub kind: String,
    pub lang: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Edition {
    pub date: Option<NaiveDate>,
    #[serde(rename = "refreshIn")]
    pub refresh_in: u32,
    pub articles: Vec<Article>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Issue {
    pub date: NaiveDate,
    pub articles: Vec<Article>,
}

impl Issue {
    pub fn valid_for(&self, date: NaiveDate) -> bool {
        self.date == date
            && (1..=8).contains(&self.articles.len())
            && self.articles.iter().all(|a| {
                a.url.starts_with("https://")
                    && !a.text.trim().is_empty()
                    && !a.title.trim().is_empty()
                    && !a.paper.trim().is_empty()
                    && !a.country.trim().is_empty()
                    && matches!(a.lang.as_str(), "en" | "de" | "es")
            })
    }
}
