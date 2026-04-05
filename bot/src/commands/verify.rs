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

use crate::db::{apply_verified_roles, fetch_linked_account};
use crate::error::Error;
use crate::polytoria;
use crate::structs::{Command, Context};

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

fn cancel_button() -> CreateButton<'static> {
    CreateButton::new("cancel")
        .label("Cancel")
        .style(ButtonStyle::Danger)
}

fn bio_start_reply(bio_code: &str) -> CreateReply<'static> {
    let bio_row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("verify_bio_check")
            .label("I've updated my bio")
            .style(ButtonStyle::Primary),
        cancel_button(),
    ]));
    CreateReply::new()
        .content(format!(
            "Add the following code to your Polytoria bio, then click the button below.\n\n\
            ```{bio_code}```"
        ))
        .components(vec![bio_row])
}

async fn verify_bio(
    ctx: Context<'_>,
    interaction: &ComponentInteraction,
    nonce: &str,
    bio_code: &str,
    user_id: u64,
) -> Result<bool, Error> {
    let p_user = polytoria::get_user(user_id).await?;

    if !p_user.description.is_some_and(|d| d.contains(bio_code)) {
        _ = interaction
            .edit_response(
                ctx.http(),
                EditInteractionResponse::new()
                    .content("Code not found in your bio. Make sure you saved it and try again."),
            )
            .await;
        return Ok(false);
    }

    complete_verification(ctx, interaction, nonce, user_id, &p_user.username).await?;

    Ok(true)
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

async fn complete_verification(
    ctx: Context<'_>,
    interaction: &ComponentInteraction,
    nonce: &str,
    user_id: u64,
    username: &str,
) -> Result<(), Error> {
    let pool = &ctx.data().pool;
    delete_session(pool, nonce).await?;

    let discord_id = interaction.user.id.get() as i64;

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
        user_id as i64,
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

#[poise::command(slash_command, ephemeral)]
async fn verify(
    ctx: Context<'_>,
    #[description = "Your Polytoria username (defaults to your primary account)"] username: Option<
        String,
    >,
) -> Result<(), Error> {
    let pool = &ctx.data().pool;
    let discord_id = ctx.author().id.get() as i64;
    let guild_id = ctx.guild_id().map(|g| g.get() as i64);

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

    let p_user = if let Some(ref name) = username {
        polytoria::find_user(name).await?
    } else {
        let linked = fetch_linked_account(pool, None, Some(discord_id), None, None).await?;

        if let Some(account) = linked {
            polytoria::user::UserLookup {
                id: account.user_id as u64,
                username: account.username,
            }
        } else {
            ctx.say(
                "You don't have a primary account linked. Please provide your Polytoria username.",
            )
            .await?;
            return Ok(());
        }
    };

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
        p_user.id as i64,
        p_user.username,
    )
    .execute(pool)
    .await?;

    let handle = ctx.send(bio_start_reply(&bio_code)).await?;

    let msg = handle.message().await?;

    let mut stream = ComponentInteractionCollector::new(ctx.serenity_context())
        .author_id(ctx.author().id)
        .message_id(msg.id)
        .timeout(Duration::from_secs(300))
        .stream();

    while let Some(interaction) = stream.next().await {
        match interaction.data.custom_id.as_str() {
            "verify_bio_check" => {
                if verify_bio(ctx, &interaction, &nonce, &bio_code, p_user.id).await? {
                    return Ok(());
                }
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

pub fn commands() -> [Command; 1] {
    [verify()]
}
