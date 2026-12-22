//! Ranks players by the all-time totals saved from the Minecraft server.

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

const TICKS_PER_HOUR: f64 = 72_000.0;
const CENTIMETERS_PER_KILOMETER: f64 = 100_000.0;
const MAX_ENTRIES: usize = 20;

#[derive(Clone, Copy, poise::ChoiceParameter)]
enum LeaderboardStat {
    #[name = "Mob kills"]
    MobKills,
    Deaths,
    #[name = "Walk (km)"]
    WalkKm,
    #[name = "Play time (hours)"]
    PlayTicks,
}

impl LeaderboardStat {
    fn label(self) -> &'static str {
        match self {
            Self::MobKills => "Mob Kills",
            Self::Deaths => "Deaths",
            Self::WalkKm => "Distance Walked",
            Self::PlayTicks => "Play Time",
        }
    }

    fn value(self, player: &PlayerStats) -> u64 {
        match self {
            Self::MobKills => player.mob_kills,
            Self::Deaths => player.deaths,
            Self::WalkKm => player.walk_cm,
            Self::PlayTicks => player.play_ticks,
        }
    }

    fn format(self, value: u64) -> String {
        match self {
            Self::MobKills => format!("{value} kills"),
            Self::Deaths => format!("{value} deaths"),
            Self::WalkKm => format!("{:.2} km", value as f64 / CENTIMETERS_PER_KILOMETER),
            Self::PlayTicks => format!("{:.2} hours", value as f64 / TICKS_PER_HOUR),
        }
    }
}

#[poise::command(
    slash_command,
    description_localized("en-US", "Show the all-time Minecraft leaderboard")
)]
pub async fn leaderboard(
    ctx: Context<'_>,
    #[description = "Statistic to rank by (defaults to mob kills)"] stat: Option<LeaderboardStat>,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let stat = stat.unwrap_or(LeaderboardStat::MobKills);
    let snapshot = ctx.data().player_stats.snapshot().await;
    ctx.send(
        CreateReply::default()
            .ephemeral(true)
            .embed(leaderboard_embed(stat, &snapshot)),
    )
    .await?;
    Ok(())
}

fn leaderboard_embed(stat: LeaderboardStat, snapshot: &StatsSnapshot) -> CreateEmbed {
    if snapshot.players.is_empty() {
        return CreateEmbed::new()
            .title("No player stats received yet")
            .description(
                "The Minecraft server has not sent its stats to the bot. They arrive shortly after the server starts.",
            )
            .color(0xee6268);
    }

    let mut ranked = snapshot
        .players
        .iter()
        .map(|player| (stat.value(player), display_name(player)))
        .filter(|(value, _)| *value > 0)
        .collect::<Vec<_>>();
    ranked.sort_by_key(|(value, name)| (Reverse(*value), name.to_lowercase()));

    let entries = if ranked.is_empty() {
        "No recorded stats yet.".to_owned()
    } else {
        ranked
            .iter()
            .take(MAX_ENTRIES)
            .enumerate()
            .map(|(index, (value, name))| {
                format!("**{}.** `{name}` — {}", index + 1, stat.format(*value))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    CreateEmbed::new()
        .title(format!("🏆 {}", stat.label()))
        .description(format!(
            "{entries}\n\nUpdated <t:{}:R>",
            snapshot.updated_at
        ))
        .color(0xf4af49)
        .footer(CreateEmbedFooter::new("All-time totals"))
}

fn display_name(player: &PlayerStats) -> String {
    match &player.name {
        Some(name) => name.replace('`', "'"),
        None => format!(
            "Unknown ({})",
            player.uuid.chars().take(8).collect::<String>()
        ),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/commands/leaderboard.rs"]
mod tests;
