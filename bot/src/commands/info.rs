use std::sync::LazyLock;

use poise::CreateReply;
use poise::serenity_prelude::builder::*;
use poise::serenity_prelude::{MessageFlags, SeparatorSpacingSize, UserId};
use regex::Regex;
use sqlx::PgPool;
use torialink_common::models::LinkedAccount;

use crate::error::Error;
use crate::polytoria;
use crate::structs::{Command, Context};

static USER_MENTION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^<@!?(?P<id>[0-9]{17,20})>$").unwrap());

fn strip_mention(s: &str) -> Option<u64> {
    USER_MENTION_RE
        .captures(s)?
        .name("id")?
        .as_str()
        .parse()
        .ok()
}

enum ParseInfoTargetError {
    Empty,
}

enum InfoTarget<'a> {
    Discord(u64),
    Polytoria(u64),
    PolytoriaUsername(&'a str),
}

impl<'a> TryFrom<&'a str> for InfoTarget<'a> {
    type Error = ParseInfoTargetError;

    fn try_from(s: &'a str) -> Result<Self, Self::Error> {
        if let Some(id) = strip_mention(s) {
            return Ok(InfoTarget::Discord(id));
        }

        if let Ok(id) = s.parse::<u64>() {
            if (17..=20).contains(&s.len()) {
                return Ok(InfoTarget::Discord(id));
            }
            return Ok(InfoTarget::Polytoria(id));
        }

        if !s.is_empty() {
            return Ok(InfoTarget::PolytoriaUsername(s));
        }

        Err(ParseInfoTargetError::Empty)
    }
}

async fn fetch_linked_account(
    pool: &PgPool,
    guild_id: Option<i64>,
    discord_id: Option<i64>,
    user_id: Option<i64>,
    username: Option<&str>,
) -> Result<Option<LinkedAccount>, sqlx::Error> {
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
                    AND (
                        gao.user_id IS NOT NULL
                        OR (
                            la.is_primary = TRUE
                            AND NOT EXISTS (
                                SELECT 1 FROM guild_account_overrides
                                WHERE discord_id = $1 AND guild_id = $2
                            )
                        )
                    )
                LIMIT 1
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
                "SELECT * FROM linked_accounts WHERE discord_id = $1 AND is_primary = TRUE LIMIT 1",
                discord_id
            )
            .fetch_optional(pool)
            .await
        }
        (_, _, Some(user_id), _) => {
            sqlx::query_as!(
                LinkedAccount,
                "SELECT * FROM linked_accounts WHERE user_id = $1 AND is_primary = TRUE LIMIT 1",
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

#[poise::command(slash_command)]
async fn info(
    ctx: Context<'_>,
    #[description = "The Polytoria username, ID, or Discord user to target"] target: Option<String>,
) -> Result<(), Error> {
    let Some(linked_account) = ({
        let pool = &ctx.data().pool;
        let guild_id = ctx.guild_id().map(|g| g.get() as i64);
        match target.as_deref().map(InfoTarget::try_from) {
            Some(Ok(InfoTarget::Discord(d_id))) => {
                fetch_linked_account(pool, guild_id, Some(d_id as i64), None, None).await?
            }
            Some(Ok(InfoTarget::Polytoria(u_id))) => {
                fetch_linked_account(pool, None, None, Some(u_id as i64), None).await?
            }
            Some(Ok(InfoTarget::PolytoriaUsername(u))) => {
                fetch_linked_account(pool, None, None, None, Some(u)).await?
            }
            Some(Err(_)) => return Ok(()),
            None => {
                let discord_id = ctx.author().id.get() as i64;
                fetch_linked_account(pool, guild_id, Some(discord_id), None, None).await?
            }
        }
    }) else {
        ctx.say("This user is not verified with Torialink!").await?;
        return Ok(());
    };

    let p_user = polytoria::get_user(linked_account.user_id as u64).await?;

    let container1 = CreateComponent::Container(CreateContainer::new(vec![
        CreateContainerComponent::TextDisplay(CreateTextDisplay::new(format!(
            "### [{0}](https://polytoria.com/u/{0}) ({1})",
            p_user.username, p_user.id
        ))),
        CreateContainerComponent::Section(CreateSection::new(
            vec![
                CreateSectionComponent::TextDisplay(CreateTextDisplay::new(
                    "## Polytoria Information",
                )),
                CreateSectionComponent::TextDisplay(CreateTextDisplay::new(format!(
                    "### @{}",
                    p_user.username
                ))),
                CreateSectionComponent::TextDisplay(CreateTextDisplay::new(format!(
                    "Account Created: <t:{}:F>",
                    p_user.registered_at.timestamp()
                ))),
            ],
            CreateSectionAccessory::Thumbnail(CreateThumbnail::new(CreateUnfurledMediaItem::new(
                p_user.thumbnail.icon,
            ))),
        )),
        CreateContainerComponent::Separator(
            CreateSeparator::new()
                .divider(true)
                .spacing(SeparatorSpacingSize::Small),
        ),
        CreateContainerComponent::TextDisplay(CreateTextDisplay::new("## Description")),
        CreateContainerComponent::TextDisplay(CreateTextDisplay::new(
            p_user.description.as_deref().unwrap_or("None provided."),
        )),
    ]));

    let d_user = {
        let discord_id = linked_account.discord_id as u64;
        if ctx.author().id == discord_id {
            ctx.author()
        } else {
            &ctx.http().get_user(UserId::new(discord_id)).await?
        }
    };

    let container2 = CreateComponent::Container(CreateContainer::new(vec![
        CreateContainerComponent::Section(CreateSection::new(
            vec![
                CreateSectionComponent::TextDisplay(CreateTextDisplay::new(
                    "## Discord Information",
                )),
                CreateSectionComponent::TextDisplay(CreateTextDisplay::new(format!(
                    "### @{}",
                    d_user.name
                ))),
                CreateSectionComponent::TextDisplay(CreateTextDisplay::new(format!(
                    "Account Created: <t:{}:F>",
                    d_user.id.created_at().timestamp()
                ))),
            ],
            CreateSectionAccessory::Thumbnail(CreateThumbnail::new(CreateUnfurledMediaItem::new(
                d_user
                    .avatar_url()
                    .unwrap_or_else(|| d_user.default_avatar_url()),
            ))),
        )),
    ]));

    ctx.send(
        CreateReply::new()
            .components(vec![container1, container2])
            .flags(MessageFlags::IS_COMPONENTS_V2),
    )
    .await?;

    Ok(())
}

pub fn commands() -> [Command; 1] {
    [info()]
}
