use std::time::Duration;

use futures::StreamExt;
use poise::serenity_prelude::builder::*;
use poise::serenity_prelude::{
    ButtonStyle, ComponentInteraction, ComponentInteractionCollector, ComponentInteractionDataKind,
    CreateQuickModal, QuickModal, futures,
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

// TODO: Fix modal dismissal causing components to become unresponsive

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

    let action_row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("next")
            .label("Next")
            .style(ButtonStyle::Primary),
        CreateButton::new("cancel")
            .label("Cancel")
            .style(ButtonStyle::Secondary),
    ]));

    let handle = ctx
        .send(CreateReply::new().embed(embed).components(vec![action_row]))
        .await?;

    let msg = handle.message().await?;

    let mut stream = ComponentInteractionCollector::new(ctx.serenity_context())
        .author_id(ctx.author().id)
        .message_id(msg.id)
        .timeout(Duration::from_mins(5))
        .stream();

    let cancelled = loop {
        match stream.next().await {
            None => break true,
            Some(interaction) => match interaction.data.custom_id.as_str() {
                "next" => {
                    defer_update(ctx, &interaction).await?;
                    break false;
                }
                "cancel" => {
                    defer_update(ctx, &interaction).await?;
                    break true;
                }
                _ => {}
            },
        }
    };

    if cancelled {
        handle
            .edit(
                ctx,
                CreateReply::new()
                    .content("Setup cancelled.")
                    .components(&[]),
            )
            .await?;
        return Ok(());
    }

    let nickname_embed = setup_embed(
        "Should your members be given a different nickname? By default, Torialink will name \
        users as their Polytoria username.\n\nYou can select a preset, or make your own nickname template.",
    );

    let nickname_select =
        CreateComponent::ActionRow(CreateActionRow::SelectMenu(CreateSelectMenu::new(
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
            CreateReply::new()
                .embed(nickname_embed)
                .components(vec![nickname_select]),
        )
        .await?;

    let mut stream = ComponentInteractionCollector::new(ctx.serenity_context())
        .author_id(ctx.author().id)
        .message_id(msg.id)
        .timeout(Duration::from_mins(5))
        .stream();

    let nickname_template = loop {
        match stream.next().await {
            None => {
                timeout(ctx, &handle).await?;
                return Ok(());
            }
            Some(interaction) => {
                if interaction.data.custom_id.as_str() == "preset_template" {
                    let Some(value) =
                        (if let ComponentInteractionDataKind::StringSelect { values } =
                            &interaction.data.kind
                        {
                            values.first()
                        } else {
                            None
                        })
                    else {
                        continue;
                    };

                    match value.as_str() {
                        "polytoria_username" => {
                            defer_update(ctx, &interaction).await?;
                            break NicknameTemplate::PolyUsername;
                        }
                        "discord_polytoria_username" => {
                            defer_update(ctx, &interaction).await?;
                            break NicknameTemplate::DiscordAndPoly;
                        }
                        "no_nickname" => {
                            defer_update(ctx, &interaction).await?;
                            break NicknameTemplate::Disabled;
                        }
                        "custom_template" => {
                            let modal = CreateQuickModal::new("Make a custom nickname template")
                                .short_field("Template")
                                .timeout(Duration::from_mins(1));
                            if let Some(response) = interaction
                                .quick_modal(ctx.serenity_context(), modal)
                                .await?
                            {
                                let template = response.inputs[0].to_string();
                                response
                                    .interaction
                                    .create_response(
                                        ctx.http(),
                                        CreateInteractionResponse::Acknowledge,
                                    )
                                    .await?;
                                break NicknameTemplate::Custom(template);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    };

    let verified_role_embed = setup_embed(
        "Do you want to change the name of your **Verified** role? \
        This is the role that Torialink will give to users when they verify.\n\n\
        Click **Change the name** to set a custom name, or **Disable** to not grant any role on verification.",
    );

    let verified_role_row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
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
        .edit(
            ctx,
            CreateReply::new()
                .embed(verified_role_embed)
                .components(vec![verified_role_row]),
        )
        .await?;

    let mut stream = ComponentInteractionCollector::new(ctx.serenity_context())
        .author_id(ctx.author().id)
        .message_id(msg.id)
        .timeout(Duration::from_mins(5))
        .stream();

    let verified_role = loop {
        match stream.next().await {
            None => {
                timeout(ctx, &handle).await?;
                return Ok(());
            }
            Some(interaction) => match interaction.data.custom_id.as_str() {
                "leave_as_default" => {
                    defer_update(ctx, &interaction).await?;
                    break VerifiedRole::Default;
                }
                "change_name" => {
                    let modal = CreateQuickModal::new("Change Verified role name")
                        .short_field("Name")
                        .timeout(Duration::from_mins(1));
                    if let Some(response) = interaction
                        .quick_modal(ctx.serenity_context(), modal)
                        .await?
                    {
                        let name = response.inputs[0].to_string();
                        response
                            .interaction
                            .create_response(ctx.http(), CreateInteractionResponse::Acknowledge)
                            .await?;
                        break VerifiedRole::Custom(name);
                    }
                }
                "disable_verified_role" => {
                    defer_update(ctx, &interaction).await?;
                    break VerifiedRole::Disabled;
                }
                _ => {}
            },
        }
    };

    let nickname_sync = !matches!(nickname_template, NicknameTemplate::Disabled);

    let mut description = String::from(
        "You have reached the end of setup. \
        Please confirm the following settings before finishing.\n\n",
    );
    description.push_str(&format!(
        "**Nickname template:** {}\n",
        nickname_template.label()
    ));
    description.push_str(&format!("**Verified role:** {}\n", verified_role.label()));

    let confirmation_embed = CreateEmbed::new()
        .title("Setup Confirmation")
        .description(description);

    let confirm_row = CreateComponent::ActionRow(CreateActionRow::buttons(vec![
        CreateButton::new("finish")
            .label("Finish")
            .style(ButtonStyle::Primary),
        CreateButton::new("cancel")
            .label("Cancel")
            .style(ButtonStyle::Secondary),
    ]));

    handle
        .edit(
            ctx,
            CreateReply::new()
                .embed(confirmation_embed)
                .components(vec![confirm_row]),
        )
        .await?;

    let collector = ComponentInteractionCollector::new(ctx.serenity_context())
        .author_id(ctx.author().id)
        .message_id(msg.id)
        .timeout(Duration::from_mins(5));

    if let Some(interaction) = collector.await {
        match interaction.data.custom_id.as_str() {
            "finish" => {
                defer_update(ctx, &interaction).await?;

                let guild_id = ctx.guild_id().expect("guild-only command");

                let verified_role_id = if let Some(name) = verified_role.name() {
                    let role = guild_id
                        .create_role(ctx.http(), EditRole::new().name(name).colour(0x90EE90))
                        .await?;
                    Some(role.id.get() as i64)
                } else {
                    None
                };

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
                        nickname_template.template(),
                    )
                    .execute(&ctx.data().pool)
                    .await?;

                    handle
                        .edit(
                            ctx,
                            CreateReply::new()
                                .content(
                                    "Setup complete! Torialink is now configured for your server.",
                                )
                                .components(&[]),
                        )
                        .await?;
                } else {
                    handle
                        .edit(
                            ctx,
                            CreateReply::new()
                                .content(
                                    "Setup complete, but the Verified role is disabled - \
                                    no roles will be granted on verification. \
                                    You can re-run `/setup` at any time to change this.",
                                )
                                .components(&[]),
                        )
                        .await?;
                }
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
            }
            _ => {}
        }
    } else {
        timeout(ctx, &handle).await?;
    }

    Ok(())
}

pub fn commands() -> [Command; 1] {
    [setup()]
}
