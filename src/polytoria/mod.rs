pub mod user;

use std::sync::LazyLock;

use reqwest::{Client, Error as ReqwestError};

static CLIENT: LazyLock<Client> = LazyLock::new(Client::new);
const BASE_URL: &str = "https://api.polytoria.com/v1";

pub async fn get_user(id: i64) -> Result<user::User, ReqwestError> {
    let url = format!("{BASE_URL}/users/{id}");
    let user = CLIENT
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(user)
}

pub async fn find_user(name: &str) -> Result<user::UserLookup, ReqwestError> {
    let url = format!("{BASE_URL}/users/find");
    let user_lookup = CLIENT
        .get(url)
        .query(&[("username", name)])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(user_lookup)
}
