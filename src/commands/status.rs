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
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let app = &ctx.data().trigger_app;
    let mut latest = check_status(app).await;
    let reply = ctx
        .send(
            CreateReply::default()
                .ephemeral(true)
                .embed(latest.clone())
                .components(refresh_row(false)),
        )
        .await?;
    let discord = ctx.serenity_context();
    let mut refreshes = ComponentInteractionCollector::new(discord)
        .author_id(ctx.author().id)
        .message_id(reply.message().await?.id)
        .custom_ids(vec!["status:refresh".into()])
        .timeout(Duration::from_secs(300))
        .stream();

    while let Some(click) = refreshes.next().await {
        // Acknowledge immediately and prevent repeated clicks during a slow check.
        click
            .create_response(
                discord,
                CreateInteractionResponse::UpdateMessage(
                    CreateInteractionResponseMessage::new().components(refresh_row(true)),
                ),
            )
            .await?;
        latest = check_status(app).await;
        click
            .edit_response(
                discord,
                EditInteractionResponse::new()
                    .embed(latest.clone())
                    .components(refresh_row(false)),
            )
            .await?;
    }

    reply
        .edit(ctx, CreateReply::default().embed(latest).components(vec![]))
        .await?;
    Ok(())
}

fn refresh_row(checking: bool) -> Vec<CreateActionRow> {
    vec![CreateActionRow::Buttons(vec![
        CreateButton::new("status:refresh")
            .label(if checking {
                "Checking…"
            } else {
                "↻ Refresh"
            })
            .style(ButtonStyle::Primary)
            .disabled(checking),
    ])]
}

async fn check_status(app: &TriggerApp) -> CreateEmbed {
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
    status_embed(status.as_ref())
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
            .description("The server is offline. Refresh to check again.");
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
