use std::sync::atomic::AtomicBool;
use std::time::Instant;

use sqlx::PgPool;

use crate::error::Error;

pub type Context<'a> = poise::Context<'a, Data, Error>;
pub type Command = poise::Command<Data, Error>;

pub struct Data {
    pub time_started: Instant,
    pub has_started: AtomicBool,
    pub pool: PgPool,
}
