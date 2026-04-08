use std::borrow::Cow;
use std::time::Duration;

use poise::serenity_prelude::builder::*;
use poise::serenity_prelude::{
    ButtonStyle, ComponentInteraction, ComponentInteractionCollector, ComponentInteractionDataKind,
    CreateQuickModal, MessageId, QuickModal, QuickModalResponse,
};
use poise::{CreateReply, ReplyHandle};

use crate::error::Error;
use crate::types::{Command, Context};

enum NicknameTemplate {
    PolyUsername,
    DiscordAndPoly,
    Custom(String),
    Disabled,
}

impl NicknameTemplate {
    fn label(&self) -> &str {
        match self {
            Self::PolyUsername => "Polytoria Username (default)",
            Self::DiscordAndPoly => "Discord Username (@Polytoria Username)",
            Self::Custom(s) => s.as_str(),
            Self::Disabled => "Disabled - users keep their Discord username",
        }
    }

    fn template(&self) -> Option<&str> {
        match self {
            Self::PolyUsername => None,
            Self::DiscordAndPoly => Some("{discord_username} (@{polytoria_username})"),
            Self::Custom(s) => Some(s.as_str()),
            Self::Disabled => None,
        }
    }
}

enum VerifiedRole {
    Default,
    Custom(String),
    Disabled,
}

impl VerifiedRole {
    fn label(&self) -> &str {
        match self {
            Self::Default => "Verified (default)",
            Self::Custom(s) => s.as_str(),
            Self::Disabled => "Disabled - no role will be granted on verification",
        }
    }

    fn name(&self) -> Option<&str> {
        match self {
            Self::Default => Some("Verified"),
            Self::Custom(s) => Some(s.as_str()),
            Self::Disabled => None,
        }
    }
}

enum SetupState {
    Start,
    Nickname,
    VerifiedRole {
        nickname: NicknameTemplate,
    },
    Confirm {
        nickname: NicknameTemplate,
        role: VerifiedRole,
    },
    Done,
    Cancelled,
}

fn setup_embed(description: impl Into<String>) -> CreateEmbed<'static> {
    CreateEmbed::new()
        .title("Setup Torialink")
        .description(description.into())
}

async fn defer_update(ctx: Context<'_>, interaction: &ComponentInteraction) -> Result<(), Error> {
    interaction
        .create_response(ctx.http(), CreateInteractionResponse::Acknowledge)
        .await?;
    Ok(())
}

async fn timeout(ctx: Context<'_>, handle: &ReplyHandle<'_>) -> Result<(), Error> {
    handle
        .edit(
            ctx,
            CreateReply::new()
                .content("Setup timed out.")
                .components(&[]),
        )
        .await?;
    Ok(())
}

async fn wait_for_interaction(
    ctx: Context<'_>,
    msg_id: MessageId,
    timeout: Duration,
) -> Option<ComponentInteraction> {
    ComponentInteractionCollector::new(ctx.serenity_context())
        .author_id(ctx.author().id)
        .message_id(msg_id)
        .timeout(timeout)
        .await
}

async fn handle_modal(
    ctx: Context<'_>,
    interaction: &ComponentInteraction,
    modal: CreateQuickModal<'_>,
) -> Result<Option<QuickModalResponse>, Error> {
    let response = interaction
        .quick_modal(ctx.serenity_context(), modal)
        .await?;

    if let Some(r) = &response {
        r.interaction
            .create_response(ctx.http(), CreateInteractionResponse::Acknowledge)
            .await?;
    }

    Ok(response)
}

async fn start_step(
    ctx: Context<'_>,
    handle: &ReplyHandle<'_>,
    msg_id: MessageId,
) -> Result<SetupState, Error> {
    let Some(interaction) = wait_for_interaction(ctx, msg_id, Duration::from_mins(5)).await else {
        timeout(ctx, handle).await?;
        return Ok(SetupState::Cancelled);
    };

    match interaction.data.custom_id.as_str() {
        "next" => {
            defer_update(ctx, &interaction).await?;
            Ok(SetupState::Nickname)
        }
        "cancel" => {
            defer_update(ctx, &interaction).await?;
            handle
                .edit(
                    ctx,
                    CreateReply::new()
                        .content("Setup cancelled.")
                        .components(&[]),
                )
                .await?;
            Ok(SetupState::Cancelled)
        }
        _ => Ok(SetupState::Start),
    }
}

async fn nickname_step(
    ctx: Context<'_>,
    handle: &ReplyHandle<'_>,
    msg_id: MessageId,
) -> Result<SetupState, Error> {
    let embed = setup_embed(
        "Should your members be given a different nickname? By default, Torialink will name \
        users as their Polytoria username.\n\nYou can select a preset, or make your own nickname template.",
    );

    let select = CreateComponent::ActionRow(CreateActionRow::SelectMenu(CreateSelectMenu::new(
        "preset_template",
        CreateSelectMenuKind::String {
            options: Cow::Owned(vec![
                CreateSelectMenuOption::new(
                    NicknameTemplate::PolyUsername.label(),
                    "polytoria_username",
                ),
                CreateSelectMenuOption::new(
                    NicknameTemplate::DiscordAndPoly.label(),
                    "discord_polytoria_username",
                ),
                CreateSelectMenuOption::new("Do not nickname users", "no_nickname"),
                CreateSelectMenuOption::new(
                    "Make your own nickname template...",
                    "custom_template",
                ),
            ]),
        },
    )));

    handle
        .edit(
            ctx,
            CreateReply::new().embed(embed).components(vec![select]),
        )
        .await?;

    let Some(interaction) = wait_for_interaction(ctx, msg_id, Duration::from_mins(5)).await else {
        timeout(ctx, handle).await?;
        return Ok(SetupState::Cancelled);
    };

    if interaction.data.custom_id == "preset_template" {
        let value = match &interaction.data.kind {
            ComponentInteractionDataKind::StringSelect { values } => &values[0],
            _ => unreachable!(),
        };

        match value.as_str() {
            "polytoria_username" => {
                defer_update(ctx, &interaction).await?;
                return Ok(SetupState::VerifiedRole {
                    nickname: NicknameTemplate::PolyUsername,
                });
            }
            "discord_polytoria_username" => {
                defer_update(ctx, &interaction).await?;
                return Ok(SetupState::VerifiedRole {
                    nickname: NicknameTemplate::DiscordAndPoly,
                });
            }
            "no_nickname" => {
                defer_update(ctx, &interaction).await?;
                return Ok(SetupState::VerifiedRole {
                    nickname: NicknameTemplate::Disabled,
                });
            }
            "custom_template" => {
                let modal = CreateQuickModal::new("Make a custom nickname template")
                    .short_field("Template")
                    .timeout(Duration::from_secs(60));

                if let Some(response) = handle_modal(ctx, &interaction, modal).await? {
                    let template = response.inputs[0].as_str().to_owned();
                    return Ok(SetupState::VerifiedRole {
                        nickname: NicknameTemplate::Custom(template),
                    });
                }

                return Ok(SetupState::Nickname);
            }
            _ => {}
        }
    }

    Ok(SetupState::Nickname)
}

async fn verified_role_step(
    ctx: Context<'_>,
    handle: &ReplyHandle<'_>,
    msg_id: MessageId,
    nickname: NicknameTemplate,
) -> Result<SetupState, Error> {
    let embed = setup_embed(
        "Do you want to change the name of your **Verified** role? \
        This is the role that Torialink will give to users when they verify.",
    );

    let row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("leave_as_default")
            .label("Leave as default (Verified)")
            .style(ButtonStyle::Secondary),
        CreateButton::new("change_name")
            .label("Change the name")
            .style(ButtonStyle::Primary),
        CreateButton::new("disable_verified_role")
            .label("Disable")
            .style(ButtonStyle::Danger),
    ]));

    handle
        .edit(ctx, CreateReply::new().embed(embed).components(vec![row]))
        .await?;

    let Some(interaction) = wait_for_interaction(ctx, msg_id, Duration::from_mins(5)).await else {
        timeout(ctx, handle).await?;
        return Ok(SetupState::Cancelled);
    };

    match interaction.data.custom_id.as_str() {
        "leave_as_default" => {
            defer_update(ctx, &interaction).await?;
            Ok(SetupState::Confirm {
                nickname,
                role: VerifiedRole::Default,
            })
        }
        "disable_verified_role" => {
            defer_update(ctx, &interaction).await?;
            Ok(SetupState::Confirm {
                nickname,
                role: VerifiedRole::Disabled,
            })
        }
        "change_name" => {
            let modal = CreateQuickModal::new("Change Verified role name")
                .short_field("Name")
                .timeout(Duration::from_secs(60));

            if let Some(response) = handle_modal(ctx, &interaction, modal).await? {
                let name = response.inputs[0].as_str().to_owned();
                return Ok(SetupState::Confirm {
                    nickname,
                    role: VerifiedRole::Custom(name),
                });
            }

            Ok(SetupState::VerifiedRole { nickname })
        }
        _ => Ok(SetupState::VerifiedRole { nickname }),
    }
}

async fn confirm_step(
    ctx: Context<'_>,
    handle: &ReplyHandle<'_>,
    msg_id: MessageId,
    nickname: NicknameTemplate,
    role: VerifiedRole,
) -> Result<SetupState, Error> {
    let mut description = String::from(
        "You have reached the end of setup. \
        Please confirm the following settings before finishing.\n\n",
    );

    description.push_str(&format!("**Nickname template:** {}\n", nickname.label()));
    description.push_str(&format!("**Verified role:** {}\n", role.label()));

    let embed = CreateEmbed::new()
        .title("Setup Confirmation")
        .description(description);

    let row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("finish")
            .label("Finish")
            .style(ButtonStyle::Primary),
        CreateButton::new("cancel")
            .label("Cancel")
            .style(ButtonStyle::Secondary),
    ]));

    handle
        .edit(ctx, CreateReply::new().embed(embed).components(vec![row]))
        .await?;

    let Some(interaction) = wait_for_interaction(ctx, msg_id, Duration::from_mins(5)).await else {
        timeout(ctx, handle).await?;
        return Ok(SetupState::Cancelled);
    };

    match interaction.data.custom_id.as_str() {
        "finish" => {
            defer_update(ctx, &interaction).await?;

            let guild_id = ctx.guild_id().unwrap();

            let verified_role_id = if let Some(name) = role.name() {
                let role = guild_id
                    .create_role(ctx.http(), EditRole::new().name(name).colour(0x90EE90))
                    .await?;
                Some(role.id.get() as i64)
            } else {
                None
            };

            let nickname_sync = !matches!(nickname, NicknameTemplate::Disabled);

            if let Some(role_id) = verified_role_id {
                sqlx::query!(
                    r#"
                    INSERT INTO guild_configs (guild_id, verified_role_id, nickname_sync, nickname_template)
                    VALUES ($1, $2, $3, $4)
                    ON CONFLICT (guild_id) DO UPDATE
                        SET verified_role_id  = EXCLUDED.verified_role_id,
                            nickname_sync      = EXCLUDED.nickname_sync,
                            nickname_template  = EXCLUDED.nickname_template,
                            updated_at         = NOW()
                    "#,
                    guild_id.get() as i64,
                    role_id,
                    nickname_sync,
                    nickname.template(),
                )
                .execute(&ctx.data().pool)
                .await?;
            }

            handle
                .edit(
                    ctx,
                    CreateReply::new()
                        .content("Setup complete!")
                        .components(&[]),
                )
                .await?;

            Ok(SetupState::Done)
        }
        "cancel" => {
            defer_update(ctx, &interaction).await?;
            handle
                .edit(
                    ctx,
                    CreateReply::new()
                        .content("Setup cancelled.")
                        .components(&[]),
                )
                .await?;
            Ok(SetupState::Cancelled)
        }
        _ => Ok(SetupState::Confirm { nickname, role }),
    }
}

/// Set up Torialink for your server
#[poise::command(
    slash_command,
    required_bot_permissions = "MANAGE_ROLES",
    default_member_permissions = "MANAGE_GUILD",
    install_context = "Guild",
    interaction_context = "Guild"
)]
async fn setup(ctx: Context<'_>) -> Result<(), Error> {
    let embed = setup_embed(
        "Thank you for choosing Torialink, the raddest Polytoria-Discord integration! \
        In a few simple prompts, we'll configure Torialink for your server.",
    );

    let row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("next")
            .label("Next")
            .style(ButtonStyle::Primary),
        CreateButton::new("cancel")
            .label("Cancel")
            .style(ButtonStyle::Secondary),
    ]));

    let handle = ctx
        .send(CreateReply::new().embed(embed).components(vec![row]))
        .await?;
    let msg = handle.message().await?;

    let mut state = SetupState::Start;

    loop {
        state = match state {
            SetupState::Start => start_step(ctx, &handle, msg.id).await?,
            SetupState::Nickname => nickname_step(ctx, &handle, msg.id).await?,
            SetupState::VerifiedRole { nickname } => {
                verified_role_step(ctx, &handle, msg.id, nickname).await?
            }
            SetupState::Confirm { nickname, role } => {
                confirm_step(ctx, &handle, msg.id, nickname, role).await?
            }
            SetupState::Done | SetupState::Cancelled => break,
        };
    }

    Ok(())
}

pub fn commands() -> [Command; 1] {
    [setup()]
}
