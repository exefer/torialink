use poise::CreateReply;
use poise::serenity_prelude::builder::*;
use poise::serenity_prelude::{MessageFlags, SeparatorSpacingSize, UserId};

use crate::db::fetch_linked_account;
use crate::error::Error;
use crate::polytoria;
use crate::types::{Command, Context};

fn strip_mention(s: &str) -> Option<u64> {
    let s = s.strip_prefix("<@")?;
    let s = s.strip_prefix('!').unwrap_or(s);
    let s = s.strip_suffix('>')?;
    s.parse().ok()
}

enum ParseLookupTargetError {
    Empty,
}

enum LookupTarget<'a> {
    Discord(u64),
    Polytoria(u64),
    PolytoriaUsername(&'a str),
}

impl<'a> TryFrom<&'a str> for LookupTarget<'a> {
    type Error = ParseLookupTargetError;

    fn try_from(s: &'a str) -> Result<Self, Self::Error> {
        if let Some(id) = strip_mention(s) {
            return Ok(LookupTarget::Discord(id));
        }

        if let Ok(id) = s.parse::<u64>() {
            if (17..=20).contains(&s.len()) {
                return Ok(LookupTarget::Discord(id));
            }
            return Ok(LookupTarget::Polytoria(id));
        }

        if !s.is_empty() {
            return Ok(LookupTarget::PolytoriaUsername(s));
        }

        Err(ParseLookupTargetError::Empty)
    }
}

/// Look up a verified user
#[poise::command(slash_command)]
async fn lookup(
    ctx: Context<'_>,
    #[description = "The Polytoria username, ID, or Discord user to target"] target: Option<String>,
) -> Result<(), Error> {
    let Some(linked_account) = ({
        let pool = &ctx.data().pool;
        let guild_id = ctx.guild_id().map(|g| g.get() as i64);
        match target.as_deref().map(LookupTarget::try_from) {
            Some(Ok(LookupTarget::Discord(d_id))) => {
                fetch_linked_account(pool, guild_id, Some(d_id as i64), None, None).await?
            }
            Some(Ok(LookupTarget::Polytoria(u_id))) => {
                fetch_linked_account(pool, None, None, Some(u_id as i64), None).await?
            }
            Some(Ok(LookupTarget::PolytoriaUsername(u))) => {
                let user_id = polytoria::find_user(u).await?.id as i64;
                fetch_linked_account(pool, None, None, Some(user_id), None).await?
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
    [lookup()]
}
