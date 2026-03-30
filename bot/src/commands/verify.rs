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

fn method_reply() -> CreateReply<'static> {
    let method_row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("verify_bio")
            .label("Verify via bio")
            .style(ButtonStyle::Primary),
        CreateButton::new("verify_game")
            .label("Verify via game")
            .style(ButtonStyle::Secondary),
        cancel_button(),
    ]));
    CreateReply::new()
        .content(
            "Choose how you'd like to verify your Polytoria account.\n\n\
            - **Bio verification** — add a short code to your Polytoria profile bio, \
            then click the button to confirm. No extra software needed. **Recommended.**\n\
            - **Game verification** — join a Polytoria game using a private link. \
            The game detects your account automatically.",
        )
        .components(vec![method_row])
}

fn bio_step_reply(bio_code: &str) -> EditInteractionResponse<'static> {
    let bio_row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("verify_bio_check")
            .label("I've updated my bio")
            .style(ButtonStyle::Primary),
        cancel_button(),
    ]));
    EditInteractionResponse::new()
        .content(format!(
            "Add the following code to your Polytoria bio, then click the button below.\n\n\
            ```{bio_code}```"
        ))
        .components(vec![bio_row])
}

fn game_step_reply(nonce: &str) -> EditInteractionResponse<'static> {
    let game_row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("verify_game_check")
            .label("I've joined the game")
            .style(ButtonStyle::Primary),
        cancel_button(),
    ]));

    // If Polytoria supports URL launch arguments the nonce can be passed
    // directly: ?nonce=<nonce>. If not, the user must copy the nonce and
    // paste it into the game manually.
    let content = format!(
        "Join the verification game using the link below, then click the button.\n\n\
        https://polytoria.com/games/1234?nonce={nonce}\n\n\
        If the link doesn't pass the code automatically, paste this code into the game when prompted:\n\
        ```{nonce}```\n\
        ⚠️ **DO NOT share this link or code with anyone.** \
        It is tied to your account and expires in 10 minutes."
    );

    EditInteractionResponse::new()
        .content(content)
        .components(vec![game_row])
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

    complete_verification(ctx, interaction, nonce, p_user.id, &p_user.username).await?;

    Ok(true)
}

async fn verify_game(
    ctx: Context<'_>,
    interaction: &ComponentInteraction,
    nonce: &str,
    user_id: u64,
    username: &str,
) -> Result<bool, Error> {
    let consumed = sqlx::query_scalar!(
        r#"
        SELECT consumed
        FROM verification_sessions
        WHERE nonce = $1
        "#,
        nonce,
    )
    .fetch_one(&ctx.data().pool)
    .await?;

    if !consumed {
        _ = interaction
            .edit_response(
                ctx.http(),
                EditInteractionResponse::new().content(
                    "You haven't joined the verification game yet. Join the game and try again.",
                ),
            )
            .await;
        return Ok(false);
    }

    complete_verification(ctx, interaction, nonce, user_id, username).await?;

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
    delete_session(&ctx.data().pool, nonce).await?;

    let inserted = sqlx::query!(
        r#"
        INSERT INTO linked_accounts (discord_id, user_id, username, is_primary)
        VALUES ($1, $2, $3, TRUE)
        ON CONFLICT (user_id) DO NOTHING
        "#,
        interaction.user.id.get() as i64,
        user_id as i64,
        username,
    )
    .execute(&ctx.data().pool)
    .await?;

    let message = if inserted.rows_affected() == 0 {
        "That Polytoria account is already linked to another Discord user."
    } else {
        "You've been verified!"
    };

    _ = interaction
        .edit_response(ctx.http(), EditInteractionResponse::new().content(message))
        .await;

    Ok(())
}

#[poise::command(slash_command, ephemeral)]
async fn verify(
    ctx: Context<'_>,
    #[description = "Your Polytoria username"] username: String,
) -> Result<(), Error> {
    let exists = sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1
            FROM verification_sessions
            WHERE discord_id = $1
              AND guild_id IS NOT DISTINCT FROM $2
              AND consumed = FALSE
        ) as "exists!"
        "#,
        ctx.author().id.get() as i64,
        ctx.guild_id().map(|g| g.get() as i64),
    )
    .fetch_one(&ctx.data().pool)
    .await?;

    if exists {
        ctx.say("You already have a verification in progress.")
            .await?;
        return Ok(());
    }

    let p_user = polytoria::find_user(&username).await?;
    let nonce = generate_nonce();
    let bio_code = derive_bio_code(&nonce);

    sqlx::query!(
        r#"
        INSERT INTO verification_sessions (nonce, discord_id, guild_id, user_id, username)
        VALUES ($1, $2, $3, $4, $5)
        "#,
        nonce,
        ctx.author().id.get() as i64,
        ctx.guild_id().map(|g| g.get() as i64),
        p_user.id as i64,
        p_user.username,
    )
    .execute(&ctx.data().pool)
    .await?;

    let handle = ctx.send(method_reply()).await?;

    let msg = handle.message().await?;

    let mut stream = ComponentInteractionCollector::new(ctx.serenity_context())
        .author_id(ctx.author().id)
        .message_id(msg.id)
        .timeout(Duration::from_secs(300))
        .stream();

    while let Some(interaction) = stream.next().await {
        match interaction.data.custom_id.as_str() {
            "verify_bio" => {
                _ = interaction
                    .edit_response(ctx.http(), bio_step_reply(&bio_code))
                    .await;
            }
            "verify_bio_check" => {
                if verify_bio(ctx, &interaction, &nonce, &bio_code, p_user.id).await? {
                    return Ok(());
                }
            }
            "verify_game" => {
                _ = interaction
                    .edit_response(ctx.http(), game_step_reply(&nonce))
                    .await;
            }
            "verify_game_check" => {
                if verify_game(ctx, &interaction, &nonce, p_user.id, &p_user.username).await? {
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

    delete_session(&ctx.data().pool, &nonce).await?;

    Ok(())
}

pub fn commands() -> [Command; 1] {
    [verify()]
}
