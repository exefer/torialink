use poise::serenity_prelude::{EditMember, Http, Member, RoleId};
use sqlx::{Error as SqlxError, PgPool};
use torialink_common::models::LinkedAccount;

use crate::error::Error;
use crate::polytoria;

pub async fn fetch_linked_account(
    pool: &PgPool,
    guild_id: Option<i64>,
    discord_id: Option<i64>,
    user_id: Option<i64>,
    username: Option<&str>,
) -> Result<Option<LinkedAccount>, SqlxError> {
    match (guild_id, discord_id, user_id, username) {
        (Some(guild_id), Some(discord_id), _, _) => {
            sqlx::query_as!(
                LinkedAccount,
                r#"
                SELECT la.*
                FROM linked_accounts la
                LEFT JOIN guild_account_overrides gao
                    ON gao.discord_id = $1
                    AND gao.guild_id = $2
                    AND gao.user_id = la.user_id
                WHERE la.discord_id = $1
                ORDER BY
                    (gao.user_id IS NOT NULL) DESC,
                    la.is_primary DESC
                LIMIT 1;
            "#,
                discord_id,
                guild_id,
            )
            .fetch_optional(pool)
            .await
        }
        (_, Some(discord_id), _, _) => {
            sqlx::query_as!(
                LinkedAccount,
                "SELECT * FROM linked_accounts WHERE discord_id = $1 AND is_primary = TRUE",
                discord_id
            )
            .fetch_optional(pool)
            .await
        }
        (_, _, Some(user_id), _) => {
            sqlx::query_as!(
                LinkedAccount,
                "SELECT * FROM linked_accounts WHERE user_id = $1 AND is_primary = TRUE",
                user_id
            )
            .fetch_optional(pool)
            .await
        }
        (_, _, _, Some(username)) => {
            sqlx::query_as!(
                LinkedAccount,
                "SELECT * FROM linked_accounts WHERE username = $1 AND is_primary = TRUE LIMIT 1",
                username
            )
            .fetch_optional(pool)
            .await
        }
        _ => Ok(None),
    }
}

pub async fn apply_verified_roles(
    http: &Http,
    pool: &PgPool,
    member: &Member,
) -> Result<(), Error> {
    let guild_id = member.guild_id.get() as i64;
    let discord_id = member.user.id.get() as i64;

    let Some(config) = sqlx::query!(
        r#"
        SELECT verified_role_id, unverified_role_id, nickname_template FROM guild_configs
        WHERE guild_id = $1
        "#,
        guild_id,
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(());
    };

    if let Some(verified_role_id) = config.verified_role_id
        && let Some(account) =
            fetch_linked_account(pool, Some(guild_id), Some(discord_id), None, None).await?
    {
        let mut roles = member.roles.to_vec();
        roles.push(RoleId::new(verified_role_id as u64));

        if let Some(unverified_role_id) = config.unverified_role_id {
            roles.retain(|r| *r != RoleId::new(unverified_role_id as u64));
        }

        let mut edit = EditMember::new().roles(roles);

        if let Some(_nickname_template) = config.nickname_template {
            // TODO: apply nickname_template from guild_configs instead of raw username
            let p_user = polytoria::get_user(account.user_id).await?;
            edit = edit.nickname(p_user.username);
        }

        _ = member
            .guild_id
            .edit_member(http, member.user.id, edit)
            .await;
    } else if let Some(unverified_role_id) = config.unverified_role_id {
        let unverified = RoleId::new(unverified_role_id as u64);
        _ = member.add_role(http, unverified, None).await;
    }

    Ok(())
}

pub async fn remove_verified_roles(
    http: &Http,
    pool: &PgPool,
    member: &Member,
) -> Result<(), Error> {
    let guild_id = member.guild_id.get() as i64;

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

    let Some(verified_role_id) = config.verified_role_id else {
        return Ok(());
    };

    let mut roles = member.roles.to_vec();
    roles.retain(|r| *r != RoleId::new(verified_role_id as u64));

    if let Some(unverified_role_id) = config.unverified_role_id {
        roles.push(RoleId::new(unverified_role_id as u64));
    }

    let edit = EditMember::new().roles(roles).nickname("");
    _ = member
        .guild_id
        .edit_member(http, member.user.id, edit)
        .await;

    Ok(())
}
