use poise::serenity_prelude::{Context, Error as SerenityError, Permissions};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum PermissionErrorType {
    #[error("missing user permissions: {0}")]
    User(Permissions),
    #[error("missing bot permissions: {0}")]
    Bot(Permissions),
}

#[derive(Error, Debug)]
pub enum Error {
    #[error(transparent)]
    Permissions(#[from] PermissionErrorType),
    #[error(transparent)]
    Serenity(#[from] SerenityError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Custom(#[from] Box<dyn std::error::Error + Send + Sync>),
}

#[expect(unused_variables, clippy::unused_async)]
pub async fn event_handler(ctx: &Context, error: Error) {}
