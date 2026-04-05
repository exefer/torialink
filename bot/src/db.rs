use sqlx::{Error as SqlxError, PgPool};
use torialink_common::models::LinkedAccount;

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
