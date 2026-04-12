use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::de::empty_string_as_none;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: i64,
    pub username: String,
    #[serde(deserialize_with = "empty_string_as_none")]
    pub description: Option<String>,
    pub thumbnail: Thumbnail,
    pub registered_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct Thumbnail {
    pub avatar: String,
    pub icon: String,
}

#[derive(Debug, Deserialize)]
pub struct UserLookup {
    pub id: i64,
    pub username: String,
}
