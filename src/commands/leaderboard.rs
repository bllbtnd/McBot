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
// Minecraft stores damage in tenths of a health point, and one heart is two health points.
const DAMAGE_PER_HEART: f64 = 20.0;
const MAX_ENTRIES: usize = 20;
const MAX_OVERVIEW_ENTRIES: usize = 3;
const COLOR: u32 = 0xf4af49;

// Discord allows at most 25 choices in a command and 25 fields in a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, poise::ChoiceParameter)]
enum LeaderboardStat {
    #[name = "Play time"]
    PlayTime,
    #[name = "Mob kills"]
    MobKills,
    #[name = "Player kills"]
    PlayerKills,
    Deaths,
    #[name = "Damage dealt"]
    DamageDealt,
    #[name = "Damage taken"]
    DamageTaken,
    #[name = "Blocks mined"]
    BlocksMined,
    #[name = "Diamond ore mined"]
    DiamondOreMined,
    #[name = "Items crafted"]
    ItemsCrafted,
    #[name = "Distance travelled"]
    DistanceTravelled,
    #[name = "Distance walked"]
    DistanceWalked,
    #[name = "Elytra distance"]
    ElytraDistance,
    Jumps,
    #[name = "Fish caught"]
    FishCaught,
    #[name = "Animals bred"]
    AnimalsBred,
    #[name = "Villager trades"]
    VillagerTrades,
}

#[derive(Clone, Copy)]
enum Unit {
    Count,
    Hours,
    Kilometers,
    Hearts,
}

impl LeaderboardStat {
    const ALL: [Self; 16] = [
        Self::PlayTime,
        Self::MobKills,
        Self::PlayerKills,
        Self::Deaths,
        Self::DamageDealt,
        Self::DamageTaken,
        Self::BlocksMined,
        Self::DiamondOreMined,
        Self::ItemsCrafted,
        Self::DistanceTravelled,
        Self::DistanceWalked,
        Self::ElytraDistance,
        Self::Jumps,
        Self::FishCaught,
        Self::AnimalsBred,
        Self::VillagerTrades,
    ];

    /// Returns the title, the name used by `scripts/minecraft-stats-sync.sh`, and the unit.
    fn details(self) -> (&'static str, &'static str, Unit) {
        match self {
            Self::PlayTime => ("⏱️ Play Time", "play_ticks", Unit::Hours),
            Self::MobKills => ("⚔️ Mob Kills", "mob_kills", Unit::Count),
            Self::PlayerKills => ("🗡️ Player Kills", "player_kills", Unit::Count),
            Self::Deaths => ("💀 Deaths", "deaths", Unit::Count),
            Self::DamageDealt => ("💥 Damage Dealt", "damage_dealt", Unit::Hearts),
            Self::DamageTaken => ("🩹 Damage Taken", "damage_taken", Unit::Hearts),
            Self::BlocksMined => ("⛏️ Blocks Mined", "blocks_mined", Unit::Count),
            Self::DiamondOreMined => ("💎 Diamond Ore Mined", "diamond_ore_mined", Unit::Count),
            Self::ItemsCrafted => ("🛠️ Items Crafted", "items_crafted", Unit::Count),
            Self::DistanceTravelled => ("🧭 Distance Travelled", "travel_cm", Unit::Kilometers),
            Self::DistanceWalked => ("🥾 Distance Walked", "walk_cm", Unit::Kilometers),
            Self::ElytraDistance => ("🪽 Elytra Distance", "elytra_cm", Unit::Kilometers),
            Self::Jumps => ("🐇 Jumps", "jumps", Unit::Count),
            Self::FishCaught => ("🎣 Fish Caught", "fish_caught", Unit::Count),
            Self::AnimalsBred => ("🐄 Animals Bred", "animals_bred", Unit::Count),
            Self::VillagerTrades => ("💰 Villager Trades", "villager_trades", Unit::Count),
        }
    }

    fn title(self) -> &'static str {
        self.details().0
    }

    fn key(self) -> &'static str {
        self.details().1
    }

    fn format(self, value: u64) -> String {
        match self.details().2 {
            Unit::Count => group_digits(value),
            Unit::Hours => format!("{:.1} h", value as f64 / TICKS_PER_HOUR),
            Unit::Kilometers => format!("{:.2} km", value as f64 / CENTIMETERS_PER_KILOMETER),
            Unit::Hearts => format!(
                "{} ❤️",
                group_digits((value as f64 / DAMAGE_PER_HEART).round() as u64)
            ),
        }
    }
}

#[poise::command(
    slash_command,
    description_localized("en-US", "Show the all-time Minecraft leaderboards")
)]
pub async fn leaderboard(
    ctx: Context<'_>,
    #[description = "Show the top 20 for one statistic (leave empty to see them all)"] stat: Option<
        LeaderboardStat,
    >,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let snapshot = ctx.data().player_stats.snapshot().await;
    let embed = if snapshot.players.is_empty() {
        no_data_embed()
    } else if let Some(stat) = stat {
        stat_embed(stat, &snapshot)
    } else {
        overview_embed(&snapshot)
    };
    ctx.send(CreateReply::default().ephemeral(true).embed(embed))
        .await?;
    Ok(())
}

fn no_data_embed() -> CreateEmbed {
    CreateEmbed::new()
        .title("No player stats received yet")
        .description(
            "The Minecraft server has not sent its stats to the bot. They arrive shortly after the server starts.",
        )
        .color(0xee6268)
}

/// Shows the best players of every statistic in one message.
fn overview_embed(snapshot: &StatsSnapshot) -> CreateEmbed {
    let fields = LeaderboardStat::ALL.map(|stat| {
        (
            stat.title(),
            ranking(stat, snapshot, MAX_OVERVIEW_ENTRIES),
            true,
        )
    });

    CreateEmbed::new()
        .title("🏆 All-Time Leaderboards")
        .description(format!("Updated <t:{}:R>", snapshot.updated_at))
        .fields(fields)
        .color(COLOR)
        .footer(CreateEmbedFooter::new(
            "Top 3 of each. Choose a stat in /leaderboard to see its top 20.",
        ))
}

fn stat_embed(stat: LeaderboardStat, snapshot: &StatsSnapshot) -> CreateEmbed {
    CreateEmbed::new()
        .title(stat.title())
        .description(format!(
            "{}\n\nUpdated <t:{}:R>",
            ranking(stat, snapshot, MAX_ENTRIES),
            snapshot.updated_at
        ))
        .color(COLOR)
        .footer(CreateEmbedFooter::new("All-time totals"))
}

fn ranking(stat: LeaderboardStat, snapshot: &StatsSnapshot, limit: usize) -> String {
    let mut ranked = snapshot
        .players
        .iter()
        .map(|player| (player.total(stat.key()), display_name(player)))
        .filter(|(value, _)| *value > 0)
        .collect::<Vec<_>>();
    if ranked.is_empty() {
        return "Nobody yet".to_owned();
    }

    ranked.sort_by_key(|(value, name)| (Reverse(*value), name.to_lowercase()));
    ranked
        .iter()
        .take(limit)
        .enumerate()
        .map(|(index, (value, name))| {
            format!("**{}.** `{name}` — {}", index + 1, stat.format(*value))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn group_digits(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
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
