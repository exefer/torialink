use std::borrow::Cow;
use std::time::Duration;

use poise::CreateReply;
use poise::serenity_prelude::builder::*;
use poise::serenity_prelude::{ComponentInteractionCollector, ComponentInteractionDataKind};

use crate::db::fetch_linked_account;
use crate::discord::remove_verified_roles;
use crate::error::Error;
use crate::types::{Command, Context};

async fn pick_from_select(
    ctx: Context<'_>,
    content: &str,
    id: &str,
    options: Vec<CreateSelectMenuOption<'_>>,
    placeholder: &'static str,
) -> Result<Option<i64>, Error> {
    let components = vec![CreateComponent::ActionRow(CreateActionRow::SelectMenu(
        CreateSelectMenu::new(
            id,
            CreateSelectMenuKind::String {
                options: Cow::Owned(options),
            },
        )
        .placeholder(placeholder),
    ))];

    let handle = ctx
        .send(CreateReply::new().content(content).components(components))
        .await?;

    let msg = handle.message().await?;

    let Some(interaction) = ComponentInteractionCollector::new(ctx.serenity_context())
        .message_id(msg.id)
        .timeout(Duration::from_secs(60))
        .await
    else {
        _ = handle
            .edit(
                ctx,
                CreateReply::new().content("Timed out.").components(&[]),
            )
            .await;
        return Ok(None);
    };

    let ComponentInteractionDataKind::StringSelect { values } = &interaction.data.kind else {
        return Ok(None);
    };

    _ = interaction
        .edit_response(
            ctx.http(),
            EditInteractionResponse::new().components(vec![]),
        )
        .await;
    Ok(Some(values[0].parse().unwrap()))
}

async fn unverify_guild(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = ctx.guild_id().unwrap().get() as i64;
    let discord_id = ctx.author().id.get() as i64;
    let pool = &ctx.data().pool;

    let is_configured = sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM guild_configs
            WHERE guild_id = $1
        ) as "exists!"
        "#,
        guild_id
    )
    .fetch_one(pool)
    .await?;

    if !is_configured {
        ctx.say("This server has not been set up for verification.")
            .await?;
        return Ok(());
    }

    if fetch_linked_account(pool, Some(guild_id), Some(discord_id), None, None)
        .await?
        .is_none()
    {
        ctx.say("You are not verified in this server.").await?;
        return Ok(());
    }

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

    if let Some(member) = ctx.author_member().await {
        remove_verified_roles(ctx.http(), pool, &member).await?;
    }

    ctx.say("Your verified role has been removed.").await?;

    Ok(())
}

async fn pick_account_to_unlink(
    ctx: Context<'_>,
    accounts: &[(i64, String, bool)],
) -> Result<Option<i64>, Error> {
    let options = accounts
        .iter()
        .map(|(user_id, username, is_primary)| {
            let label = if *is_primary {
                format!("{} (primary)", username)
            } else {
                username.clone()
            };
            CreateSelectMenuOption::new(label, user_id.to_string())
        })
        .collect();

    pick_from_select(
        ctx,
        "Which Polytoria account do you want to globally unlink?",
        "account_select",
        options,
        "Select an account to unlink",
    )
    .await
}

async fn pick_new_primary(
    ctx: Context<'_>,
    unlinking_username: &str,
    remaining: &[(i64, String)],
) -> Result<Option<i64>, Error> {
    let options = remaining
        .iter()
        .map(|(user_id, username)| {
            CreateSelectMenuOption::new(username.as_str(), user_id.to_string())
        })
        .collect();

    pick_from_select(
        ctx,
        &format!(
            "`{}` is your primary account. \
            Select which account should become the new primary:",
            unlinking_username
        ),
        "primary_select",
        options,
        "Select your new primary account",
    )
    .await
}

async fn unverify_dm(ctx: Context<'_>) -> Result<(), Error> {
    let discord_id = ctx.author().id.get() as i64;
    let pool = &ctx.data().pool;

    let accounts: Vec<(i64, String, bool)> = sqlx::query!(
        r#"
        SELECT user_id, username, is_primary FROM linked_accounts
        WHERE discord_id = $1
        ORDER BY
            is_primary DESC,
            id ASC
        "#,
        discord_id,
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| (r.user_id, r.username, r.is_primary))
    .collect();

    if accounts.is_empty() {
        ctx.say("You have no linked Polytoria accounts.").await?;
        return Ok(());
    }

    let (unlink_id, unlink_username, unlink_is_primary) = if accounts.len() == 1 {
        accounts.into_iter().next().unwrap()
    } else {
        let Some(selected) = pick_account_to_unlink(ctx, &accounts).await? else {
            return Ok(());
        };
        accounts
            .into_iter()
            .find(|(id, ..)| *id == selected)
            .unwrap()
    };

    let remaining: Vec<(i64, String)> = sqlx::query!(
        r#"
        SELECT user_id, username FROM linked_accounts
        WHERE discord_id = $1
          AND user_id != $2
          ORDER BY id ASC
        "#,
        discord_id,
        unlink_id,
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| (r.user_id, r.username))
    .collect();

    let new_primary = if unlink_is_primary && !remaining.is_empty() {
        if remaining.len() == 1 {
            remaining.into_iter().next().map(|(id, _)| id)
        } else {
            let Some(selected) = pick_new_primary(ctx, &unlink_username, &remaining).await? else {
                return Ok(());
            };
            Some(selected)
        }
    } else {
        None
    };

    if let Some(new_primary_id) = new_primary {
        sqlx::query!(
            r#"
            UPDATE linked_accounts
            SET is_primary = TRUE
            WHERE discord_id = $1
              AND user_id = $2
            "#,
            discord_id,
            new_primary_id,
        )
        .execute(pool)
        .await?;
    }

    sqlx::query!(
        r#"
        DELETE FROM linked_accounts
        WHERE discord_id = $1
          AND user_id = $2
        "#,
        discord_id,
        unlink_id,
    )
    .execute(pool)
    .await?;

    ctx.say(format!("`{}` has been unlinked.", unlink_username))
        .await?;

    Ok(())
}

/// Unverify your Polytoria account
#[poise::command(slash_command, ephemeral)]
async fn unverify(ctx: Context<'_>) -> Result<(), Error> {
    if ctx.guild_id().is_some() {
        unverify_guild(ctx).await
    } else {
        unverify_dm(ctx).await
    }
}

pub fn commands() -> [Command; 1] {
    [unverify()]
}
