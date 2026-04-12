use std::sync::atomic::Ordering;

use poise::serenity_prelude::{Context, EventHandler, FullEvent, async_trait};
use tracing::info;

use crate::discord::apply_verified_roles;
use crate::error::{self, Error};
use crate::types::Data;

pub struct Handler;

#[async_trait]
impl EventHandler for Handler {
    async fn dispatch(&self, ctx: &Context, event: &FullEvent) {
        if let Err(e) = event_handler(ctx, event).await {
            error::event_handler(ctx, e).await;
        }
    }
}

pub async fn event_handler(ctx: &Context, event: &FullEvent) -> Result<(), Error> {
    match event {
        FullEvent::Ready { data_about_bot, .. } => {
            let data = ctx.data_ref::<Data>();
            let shard_count = ctx.cache.shard_count();
            let is_last_shard = (ctx.shard_id.0 + 1) == shard_count.get();

            if is_last_shard && !data.has_started.swap(true, Ordering::SeqCst) {
                info!("Logged in as {}", data_about_bot.user.tag());
            }
        }
        FullEvent::GuildMemberAddition { new_member, .. } => {
            apply_verified_roles(&ctx.http, &ctx.data_ref::<Data>().pool, new_member).await?;
        }
        FullEvent::GuildDelete { incomplete, .. } if !incomplete.unavailable => {
            sqlx::query!(
                "DELETE FROM guild_configs WHERE guild_id = $1",
                incomplete.id.get() as i64
            )
            .execute(&ctx.data_ref::<Data>().pool)
            .await?;
        }
        _ => {}
    }

    Ok(())
}
