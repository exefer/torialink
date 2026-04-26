use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use futures::StreamExt;
use hkdf::Hkdf;
use poise::CreateReply;
use poise::serenity_prelude::builder::*;
use poise::serenity_prelude::{
    ButtonStyle, ComponentInteraction, ComponentInteractionCollector, futures,
};
use rand::RngCore;
use sha2::Sha256;
use sqlx::PgPool;

use crate::db::fetch_linked_account;
use crate::discord::apply_verified_roles;
use crate::error::Error;
use crate::polytoria;
use crate::types::{Command, Context};

fn generate_nonce() -> String {
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn derive_bio_code(nonce: &str) -> String {
    let hk = Hkdf::<Sha256>::new(None, nonce.as_bytes());
    let mut okm = [0u8; 16];
    hk.expand(b"torialink-bio-verification-v1", &mut okm)
        .expect("16 bytes is always a valid HKDF output length");
    URL_SAFE_NO_PAD.encode(okm)
}

async fn delete_session(pool: &PgPool, nonce: &str) -> Result<(), Error> {
    sqlx::query!(
        r#"
        DELETE FROM verification_sessions
        WHERE nonce = $1
        "#,
        nonce,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn upsert_guild_account_override(
    pool: &PgPool,
    discord_id: i64,
    guild_id: i64,
    user_id: i64,
) -> Result<(), Error> {
    sqlx::query!(
        r#"
        INSERT INTO guild_account_overrides (discord_id, guild_id, user_id)
        VALUES ($1, $2, $3)
        ON CONFLICT (discord_id, guild_id) DO UPDATE
        SET
            user_id = EXCLUDED.user_id
        "#,
        discord_id,
        guild_id,
        user_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn complete_verification(
    ctx: Context<'_>,
    interaction: &ComponentInteraction,
    nonce: &str,
    user_id: i64,
    username: &str,
    discord_id: i64,
    guild_id: Option<i64>,
) -> Result<(), Error> {
    let pool = &ctx.data().pool;
    delete_session(pool, nonce).await?;

    let has_primary = sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM linked_accounts
            WHERE discord_id = $1
              AND is_primary = TRUE
        ) as "exists!"
        "#,
        discord_id,
    )
    .fetch_one(pool)
    .await?;

    let res = sqlx::query!(
        r#"
        INSERT INTO linked_accounts (discord_id, user_id, username, is_primary)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (user_id) DO NOTHING
        "#,
        discord_id,
        user_id,
        username,
        !has_primary,
    )
    .execute(pool)
    .await?;

    if res.rows_affected() == 0 {
        _ = interaction
            .edit_response(
                ctx.http(),
                EditInteractionResponse::new()
                    .content("That Polytoria account is already linked to another Discord user."),
            )
            .await;
        return Ok(());
    }

    if has_primary && let Some(guild_id) = guild_id {
        upsert_guild_account_override(pool, discord_id, guild_id, user_id).await?;
    }

    _ = interaction
        .edit_response(
            ctx.http(),
            EditInteractionResponse::new().content("You've been verified!"),
        )
        .await;

    if let Some(member) = ctx.author_member().await {
        _ = apply_verified_roles(ctx.http(), pool, &member).await;
    }

    Ok(())
}

async fn run_bio_flow(
    ctx: Context<'_>,
    user_id: i64,
    username: &str,
    discord_id: i64,
    guild_id: Option<i64>,
) -> Result<(), Error> {
    let pool = &ctx.data().pool;

    let exists = sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM verification_sessions
            WHERE discord_id = $1
              AND guild_id IS NOT DISTINCT FROM $2
        ) as "exists!"
        "#,
        discord_id,
        guild_id,
    )
    .fetch_one(pool)
    .await?;

    if exists {
        ctx.say("You already have a verification in progress.")
            .await?;
        return Ok(());
    }

    let nonce = generate_nonce();
    let bio_code = derive_bio_code(&nonce);

    sqlx::query!(
        r#"
        INSERT INTO verification_sessions (nonce, discord_id, guild_id, user_id, username)
        VALUES ($1, $2, $3, $4, $5)
        "#,
        nonce,
        discord_id,
        guild_id,
        user_id,
        username,
    )
    .execute(pool)
    .await?;

    let bio_row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("verify_bio_check")
            .label("I've updated my bio")
            .style(ButtonStyle::Primary),
        CreateButton::new("cancel")
            .label("Cancel")
            .style(ButtonStyle::Danger),
    ]));
    let handle = ctx
        .send(
            CreateReply::new()
                .content(format!(
                    "Add the following code to your Polytoria bio, then click the button below.\n\n\
                    ```{bio_code}```"
                ))
                .components(vec![bio_row]),
        )
        .await?;
    let msg = handle.message().await?;
    let mut stream = ComponentInteractionCollector::new(ctx.serenity_context())
        .message_id(msg.id)
        .timeout(Duration::from_mins(5))
        .stream();

    while let Some(interaction) = stream.next().await {
        match interaction.data.custom_id.as_str() {
            "verify_bio_check" => {
                let p_user = polytoria::get_user(user_id).await?;
                if !p_user.description.is_some_and(|d| d.contains(&bio_code)) {
                    _ = interaction
                        .edit_response(
                            ctx.http(),
                            EditInteractionResponse::new().content(
                                "Code not found in your bio. Make sure you saved it and try again.",
                            ),
                        )
                        .await;
                    continue;
                }
                complete_verification(
                    ctx,
                    &interaction,
                    &nonce,
                    user_id,
                    username,
                    discord_id,
                    guild_id,
                )
                .await?;
                return Ok(());
            }
            "cancel" => break,
            _ => {}
        }
    }

    _ = handle
        .edit(
            ctx,
            CreateReply::new()
                .content("Verification timed out. Please run `/verify` again to retry.")
                .components(&[]),
        )
        .await;

    delete_session(pool, &nonce).await?;

    Ok(())
}

/// Verify your Polytoria account
#[poise::command(slash_command, ephemeral)]
async fn verify(
    ctx: Context<'_>,
    #[description = "Your Polytoria username"] username: Option<String>,
) -> Result<(), Error> {
    let pool = &ctx.data().pool;
    let discord_id = ctx.author().id.get() as i64;
    let guild_id = ctx.guild_id().map(|g| g.get() as i64);

    let p_user = if let Some(name) = &username {
        polytoria::find_user(name).await?
    } else {
        let Some(account) = fetch_linked_account(pool, None, Some(discord_id), None, None).await?
        else {
            ctx.say(
                "You don't have a primary account linked. Please provide your Polytoria username.",
            )
            .await?;
            return Ok(());
        };
        polytoria::user::UserLookup {
            id: account.user_id,
            username: account.username,
        }
    };

    if let Some(guild_id) = guild_id {
        let existing = sqlx::query!(
            r#"
            SELECT is_primary FROM linked_accounts
            WHERE discord_id = $1
              AND user_id = $2
            "#,
            discord_id,
            p_user.id,
        )
        .fetch_optional(pool)
        .await?;

        if let Some(row) = existing {
            if row.is_primary {
                sqlx::query!(
                    r#"
                    DELETE FROM guild_account_overrides
                    WHERE discord_id = $1
                      AND guild_id = $2
                    "#,
                    discord_id,
                    guild_id,
                )
                .execute(pool)
                .await?;
                ctx.say("You're already verified with your primary account in this server.")
                    .await?;
            } else {
                upsert_guild_account_override(pool, discord_id, guild_id, p_user.id).await?;
                ctx.say(format!(
                    "Your active account in this server has been set to `{}`.",
                    p_user.username
                ))
                .await?;
                if let Some(member) = ctx.author_member().await {
                    _ = apply_verified_roles(ctx.http(), pool, &member).await;
                }
            }
            return Ok(());
        }
    }

    run_bio_flow(ctx, p_user.id, &p_user.username, discord_id, guild_id).await
}

pub fn commands() -> [Command; 1] {
    [verify()]
}
