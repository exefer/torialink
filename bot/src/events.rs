use std::sync::atomic::Ordering;

use poise::serenity_prelude::{Context, EditMember, EventHandler, FullEvent, RoleId, async_trait};
use tracing::info;

use crate::db::fetch_linked_account;
use crate::error::{self, Error};
use crate::polytoria;
use crate::structs::Data;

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
            let pool = &ctx.data_ref::<Data>().pool;
            let guild_id = new_member.guild_id.get() as i64;

            let Some(config) = sqlx::query!(
                r#"
                SELECT verified_role_id, unverified_role_id FROM guild_configs
                WHERE guild_id = $1
                "#,
                guild_id,
            )
            .fetch_optional(pool)
            .await?
            else {
                return Ok(());
            };

            let discord_id = new_member.user.id.get() as i64;
            let account =
                fetch_linked_account(pool, Some(guild_id), Some(discord_id), None, None).await?;

            if let Some(account) = account {
                let p_user = polytoria::get_user(account.user_id as u64).await?;
                let verified = RoleId::new(config.verified_role_id as u64);
                let mut roles = new_member.roles.to_vec();
                roles.push(verified);
                _ = new_member
                    .guild_id
                    .edit_member(
                        &ctx.http,
                        new_member.user.id,
                        EditMember::new().nickname(p_user.username).roles(roles),
                    )
                    .await;
            } else if let Some(unverified_role_id) = config.unverified_role_id {
                let unverified = RoleId::new(unverified_role_id as u64);
                _ = new_member.add_role(&ctx.http, unverified, None).await;
            }
        }
        _ => {}
    }

    Ok(())
}
