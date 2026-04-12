mod commands;
mod db;
mod de;
mod discord;
mod error;
mod events;
mod models;
mod polytoria;
mod types;

use std::env;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use poise::serenity_prelude::{self as serenity, GatewayIntents};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;

#[cfg(unix)]
pub async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};

    let (mut s1, mut s2, mut s3) = (
        signal(SignalKind::hangup()).unwrap(),
        signal(SignalKind::interrupt()).unwrap(),
        signal(SignalKind::terminate()).unwrap(),
    );

    tokio::select! {
        _ = s1.recv() => {},
        _ = s2.recv() => {},
        _ = s3.recv() => {},
    }
}

#[cfg(windows)]
pub async fn shutdown_signal() {
    use tokio::signal::windows;

    let (mut s1, mut s2) = (windows::ctrl_c().unwrap(), windows::ctrl_break().unwrap());

    tokio::select! {
        _ = s1.recv() => {},
        _ = s2.recv() => {},
    }
}

static MIGRATOR: Migrator = sqlx::migrate!();

#[tokio::main]
async fn main() {
    _ = dotenvy::dotenv();

    tracing_subscriber::fmt().init();

    let options = poise::FrameworkOptions {
        commands: commands::commands(),
        prefix_options: poise::PrefixFrameworkOptions {
            prefix: Some(r"\".into()),
            mention_as_prefix: true,
            execute_untracked_edits: false,
            case_insensitive_commands: true,
            edit_tracker: None,
            ..Default::default()
        },
        skip_checks_for_owners: false,
        ..Default::default()
    };

    let framework = poise::Framework::new(options);

    let token = serenity::Token::from_env("BOT_TOKEN").expect("BOT_TOKEN is not set");
    let intents = GatewayIntents::MESSAGE_CONTENT
        | GatewayIntents::GUILDS
        | GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::DIRECT_MESSAGES;

    let database_url = env::var("DATABASE_URL").expect("DATABASE_URL is not set");
    let pool = PgPoolOptions::new()
        .max_connections(20)
        .min_connections(5)
        .connect(&database_url)
        .await
        .expect("can't connect to database");

    MIGRATOR
        .run(&pool)
        .await
        .expect("failed to run database migrations");

    let mut client = serenity::Client::builder(token, intents)
        .framework(Box::new(framework))
        .event_handler(Arc::new(events::Handler))
        .data(Arc::new(types::Data {
            pool,
            time_started: Instant::now(),
            has_started: AtomicBool::new(false),
        }))
        .await
        .expect("failed to create client");

    let shutdown = client.shard_manager.get_shutdown_trigger();

    tokio::spawn(async {
        shutdown_signal().await;
        shutdown();
    });

    client.start().await.unwrap();
}
