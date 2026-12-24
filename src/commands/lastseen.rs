//! Shows the last login and logout recorded for each player.

use crate::{
    Error,
    bot::{Context, check_bot_channel},
    player_stats::{PlayerStats, StatsSnapshot},
};
use poise::{
    CreateReply,
    serenity_prelude::{CreateEmbed, CreateEmbedFooter},
};
use std::cmp::Reverse;

const COLOR: u32 = 0xf4af49;
const EVENTS_PER_PAGE: usize = 25;

#[poise::command(
    slash_command,
    description_localized("en-US", "Show the last recorded player logins and logouts")
)]
pub async fn lastseen(
    ctx: Context<'_>,
    #[description = "Filter by player name (leave empty to show everyone)"] player: Option<String>,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let player_filter = player
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let snapshot = ctx.data().player_stats.snapshot().await;
    for embed in lastseen_embeds(&snapshot, player_filter) {
        ctx.send(CreateReply::default().ephemeral(true).embed(embed))
            .await?;
    }
    Ok(())
}

fn lastseen_embeds(snapshot: &StatsSnapshot, player_filter: Option<&str>) -> Vec<CreateEmbed> {
    let players = snapshot
        .players
        .iter()
        .filter(|player| match player_filter {
            Some(name) => player
                .name
                .as_deref()
                .is_some_and(|player_name| player_name.eq_ignore_ascii_case(name)),
            None => player.last_login.is_some() || player.last_logout.is_some(),
        })
        .collect::<Vec<_>>();

    if players.is_empty() {
        let (title, description) = if player_filter.is_some() {
            (
                "Player not found",
                "No player with that name was found in the saved player stats.",
            )
        } else {
            (
                "No player activity received yet",
                "Login and logout times will appear after the Minecraft server log reports player activity.",
            )
        };
        return vec![
            CreateEmbed::new()
                .title(title)
                .description(description)
                .color(COLOR),
        ];
    }

    let mut events = Vec::new();
    for player in players {
        let name = display_name(player);
        if let Some(timestamp) = player.last_login {
            events.push((timestamp, name.clone(), "logged in"));
        }
        if let Some(timestamp) = player.last_logout {
            events.push((timestamp, name, "logged out"));
        }
    }
    events.sort_by_key(|(timestamp, name, action)| {
        (Reverse(*timestamp), name.to_lowercase(), *action)
    });

    if events.is_empty() {
        return vec![
            CreateEmbed::new()
                .title("No player activity recorded yet")
                .description("No login or logout events have been recorded for this player.")
                .color(COLOR),
        ];
    }

    let page_count = events.len().div_ceil(EVENTS_PER_PAGE);
    events
        .chunks(EVENTS_PER_PAGE)
        .enumerate()
        .map(|(index, events)| {
            let title = if page_count == 1 {
                "🕒 Recent Player Activity".to_owned()
            } else {
                format!("🕒 Recent Player Activity ({}/{page_count})", index + 1)
            };
            CreateEmbed::new()
                .title(title)
                .fields(events.iter().map(|(timestamp, name, action)| {
                    (
                        format!("<t:{timestamp}:F>"),
                        format!("`{name}` {action} · <t:{timestamp}:R>"),
                        false,
                    )
                }))
                .color(COLOR)
                .footer(CreateEmbedFooter::new(
                    "Newest first · One latest login and logout per player.",
                ))
        })
        .collect()
}

fn display_name(player: &PlayerStats) -> String {
    player.name.clone().unwrap_or_else(|| {
        format!(
            "Unknown ({})",
            player.uuid.chars().take(8).collect::<String>()
        )
    })
}

#[cfg(test)]
#[path = "../../tests/unit/commands/lastseen.rs"]
mod tests;
