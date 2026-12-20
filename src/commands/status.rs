use crate::{
    Error,
    bot::{Context, check_bot_channel},
    trigger_app::{ApiReply, ServerStatus, TriggerApp},
};
use poise::{
    CreateReply,
    futures_util::StreamExt,
    serenity_prelude::{
        ButtonStyle, ComponentInteractionCollector, CreateActionRow, CreateButton, CreateEmbed,
        CreateEmbedFooter, CreateInteractionResponse, CreateInteractionResponseMessage,
        EditInteractionResponse, StatusCode, Timestamp,
    },
};
use std::time::Duration;

#[poise::command(
    slash_command,
    description_localized("en-US", "Check server status, latency and who is playing")
)]
pub async fn status(ctx: Context<'_>) -> Result<(), Error> {
    show_card(ctx, false).await
}

#[poise::command(
    slash_command,
    description_localized("en-US", "Start the Minecraft server if it is offline")
)]
pub async fn start(ctx: Context<'_>) -> Result<(), Error> {
    show_card(ctx, true).await
}

struct Card {
    embed: CreateEmbed,
    can_start: bool,
}

async fn show_card(ctx: Context<'_>, request_start: bool) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let app = &ctx.data().trigger_app;
    let mut latest = load_card(app, request_start).await;
    let reply = ctx
        .send(
            CreateReply::default()
                .ephemeral(true)
                .embed(latest.embed.clone())
                .components(buttons(latest.can_start, false)),
        )
        .await?;
    let discord = ctx.serenity_context();
    let mut clicks = ComponentInteractionCollector::new(discord)
        .author_id(ctx.author().id)
        .message_id(reply.message().await?.id)
        .custom_ids(vec!["status:refresh".into(), "status:start".into()])
        .timeout(Duration::from_secs(300))
        .stream();

    while let Some(click) = clicks.next().await {
        // Acknowledge immediately and prevent repeated clicks during a slow check.
        click
            .create_response(
                discord,
                CreateInteractionResponse::UpdateMessage(
                    CreateInteractionResponseMessage::new()
                        .components(buttons(latest.can_start, true)),
                ),
            )
            .await?;
        let start_requested = latest.can_start && click.data.custom_id == "status:start";
        latest = load_card(app, start_requested).await;
        click
            .edit_response(
                discord,
                EditInteractionResponse::new()
                    .embed(latest.embed.clone())
                    .components(buttons(latest.can_start, false)),
            )
            .await?;
    }

    reply
        .edit(
            ctx,
            CreateReply::default()
                .embed(latest.embed)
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

async fn load_card(app: &TriggerApp, request_start: bool) -> Card {
    // Serialize starts across slash commands and clicks on separate status cards.
    let _guard = if request_start {
        let Ok(guard) = app.start_lock.try_lock() else {
            return notice(
                "Start already in progress",
                "Refresh in a moment to check the server.",
                0xf4af49,
            );
        };
        Some(guard)
    } else {
        None
    };

    let result = tokio::time::timeout(Duration::from_secs(10), app.status()).await;
    let status = match result {
        Ok(Ok(ApiReply {
            status: StatusCode::OK,
            data,
            ..
        })) => data,
        Ok(Ok(reply)) => {
            eprintln!("Status check returned {}", reply.status);
            None
        }
        Ok(Err(error)) => {
            eprintln!("Status check failed: {error}");
            None
        }
        Err(_) => {
            eprintln!("Status check timed out");
            None
        }
    };
    let offline = status.as_ref().is_some_and(|s| !s.online);
    if !request_start || !offline {
        return Card {
            embed: status_embed(status.as_ref()),
            can_start: offline,
        };
    }

    match tokio::time::timeout(Duration::from_secs(10), app.redeploy()).await {
        Ok(Ok(reply)) if reply.status == StatusCode::ACCEPTED => notice(
            "🟡 Minecraft · Start queued",
            "The server may take a moment to come online. Refresh to check.",
            0xf4af49,
        ),
        Ok(Ok(reply)) if reply.status == StatusCode::CONFLICT => notice(
            "Start skipped",
            "The server may already be running or starting. Refresh to check.",
            0xf4af49,
        ),
        Ok(Ok(reply)) => {
            eprintln!("Start request returned {}", reply.status);
            notice(
                "Start request rejected",
                "The server service declined the request. Contact a server admin.",
                0xee6268,
            )
        }
        _ => notice(
            "Start unconfirmed",
            "Refresh to check the server before trying again.",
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
