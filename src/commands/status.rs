//! Displays Minecraft status and offers controls to refresh or start the server.

use crate::{
    Error,
    bot::{Context, check_bot_channel, check_bot_channel_only},
    services::server::{self, ServerCheck, StartResult, StatusAction},
    trigger_app::ServerStatus,
};
use poise::{
    CreateReply,
    futures_util::StreamExt,
    serenity_prelude::{
        ButtonStyle, ComponentInteractionCollector, CreateActionRow, CreateButton, CreateEmbed,
        CreateEmbedFooter, CreateInteractionResponse, CreateInteractionResponseMessage,
        EditInteractionResponse, Timestamp,
    },
};
use std::time::Duration;

#[poise::command(
    slash_command,
    description_localized("en-US", "Check server status, latency and who is playing")
)]
pub async fn status(ctx: Context<'_>) -> Result<(), Error> {
    show_card(ctx, StatusAction::Check, true).await
}

#[poise::command(
    slash_command,
    description_localized("en-US", "Start the Minecraft server if it is offline")
)]
pub async fn start(ctx: Context<'_>) -> Result<(), Error> {
    show_card(ctx, StatusAction::Start, false).await
}

struct Card {
    embed: CreateEmbed,
    can_start: bool,
}

async fn show_card(
    ctx: Context<'_>,
    action: StatusAction,
    require_member_role: bool,
) -> Result<(), Error> {
    let can_use_command = if require_member_role {
        check_bot_channel(&ctx).await?
    } else {
        check_bot_channel_only(&ctx).await?
    };
    if !can_use_command {
        return Ok(());
    }

    let mut current_card = card_from_server_check(
        server::check_server(&ctx.data().trigger_app, &ctx.data().start_lock, action).await,
    );
    let reply = ctx
        .send(
            CreateReply::default()
                .ephemeral(true)
                .embed(current_card.embed.clone())
                .components(buttons(current_card.can_start, false)),
        )
        .await?;
    let discord = ctx.serenity_context();
    let mut button_interactions = ComponentInteractionCollector::new(discord)
        .author_id(ctx.author().id)
        .message_id(reply.message().await?.id)
        .custom_ids(vec!["status:refresh".into(), "status:start".into()])
        .timeout(Duration::from_secs(300))
        .stream();

    while let Some(button_interaction) = button_interactions.next().await {
        // Acknowledge immediately and prevent repeated clicks during a slow check.
        button_interaction
            .create_response(
                discord,
                CreateInteractionResponse::UpdateMessage(
                    CreateInteractionResponseMessage::new()
                        .components(buttons(current_card.can_start, true)),
                ),
            )
            .await?;
        let next_action =
            if current_card.can_start && button_interaction.data.custom_id == "status:start" {
                StatusAction::Start
            } else {
                StatusAction::Check
            };
        current_card = card_from_server_check(
            server::check_server(&ctx.data().trigger_app, &ctx.data().start_lock, next_action)
                .await,
        );
        button_interaction
            .edit_response(
                discord,
                EditInteractionResponse::new()
                    .embed(current_card.embed.clone())
                    .components(buttons(current_card.can_start, false)),
            )
            .await?;
    }

    reply
        .edit(
            ctx,
            CreateReply::default()
                .embed(current_card.embed)
                .components(vec![]),
        )
        .await?;
    Ok(())
}

fn buttons(can_start: bool, checking: bool) -> Vec<CreateActionRow> {
    let mut row = vec![
        CreateButton::new("status:refresh")
            .label(if checking {
                "Checking…"
            } else {
                "↻ Refresh"
            })
            .style(ButtonStyle::Primary)
            .disabled(checking),
    ];
    if can_start {
        row.push(
            CreateButton::new("status:start")
                .label("Start server")
                .style(ButtonStyle::Success)
                .disabled(checking),
        );
    }
    vec![CreateActionRow::Buttons(row)]
}

fn notice(title: &str, text: &str, color: u32) -> Card {
    Card {
        embed: CreateEmbed::new()
            .title(title)
            .description(text)
            .color(color)
            .timestamp(Timestamp::now()),
        can_start: false,
    }
}

fn card_from_server_check(result: ServerCheck) -> Card {
    match result {
        ServerCheck::Status(server_status) => {
            let can_start = server_status
                .as_ref()
                .is_some_and(|server_status| !server_status.online);
            Card {
                embed: status_embed(server_status.as_ref()),
                can_start,
            }
        }
        ServerCheck::Start(StartResult::Queued) => notice(
            "🟡 Minecraft · Start queued",
            "The server may take a moment to come online. Refresh to check.",
            0xf4af49,
        ),
        ServerCheck::Start(StartResult::AlreadyRunning) => notice(
            "Start skipped",
            "The server may already be running or starting. Refresh to check.",
            0xf4af49,
        ),
        ServerCheck::Start(StartResult::Rejected) => notice(
            "Start request rejected",
            "The server service declined the request. Contact a server admin.",
            0xee6268,
        ),
        ServerCheck::Start(StartResult::Unconfirmed) => notice(
            "Start unconfirmed",
            "Refresh to check the server before trying again.",
            0xf4af49,
        ),
        ServerCheck::Start(StartResult::AlreadyInProgress) => notice(
            "Start already in progress",
            "Refresh in a moment to check the server.",
            0xf4af49,
        ),
    }
}

fn status_embed(status: Option<&ServerStatus>) -> CreateEmbed {
    let embed = CreateEmbed::new()
        .footer(CreateEmbedFooter::new("Last check"))
        .timestamp(Timestamp::now());
    let Some(status) = status else {
        return embed
            .color(0xf4af49)
            .title("🟠 Minecraft · Status unavailable")
            .description("I couldn’t verify the server status. Try again in a moment.");
    };
    if !status.online {
        return embed
            .color(0xee6268)
            .title("🔴 Minecraft · Offline")
            .description("Start the server or refresh to check again.");
    }

    let latency = status
        .latency_ms
        .map(|ms| format!("{ms} ms"))
        .unwrap_or_else(|| "—".into());
    embed
        .color(0x50cc89)
        .title("🟢 Minecraft · Online")
        .field("Players", status.players.len().to_string(), true)
        .field("Latency", latency, true)
        .field("Playing now", player_list(&status.players), false)
}

fn player_list(players: &[String]) -> String {
    if players.is_empty() {
        return "Nobody’s playing yet. Be the first to join!".into();
    }

    // Leave room for an overflow count within Discord's 1024-character field limit.
    let mut list = String::new();
    for (index, player) in players.iter().enumerate() {
        if list.len() + player.len() + 4 > 990 {
            list.push_str(&format!("… and {} more", players.len() - index));
            break;
        }
        if index > 0 {
            list.push_str(", ");
        }
        list.push_str(&format!("`{}`", player.replace('`', "'")));
    }
    list
}

#[cfg(test)]
#[path = "../../tests/unit/commands/status.rs"]
mod tests;
