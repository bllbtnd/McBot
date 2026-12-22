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
const OVERVIEW_ENTRIES: usize = 10;
// Discord allows 6,000 characters in a message and 4,096 in a description. These leave room for
// the title, update time and footer.
const MAX_FIELDS_LENGTH: usize = 5_700;
const MAX_LIST_LENGTH: usize = 4_000;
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
    #[description = "Rank every player by one statistic (leave empty to see them all)"]
    stat: Option<LeaderboardStat>,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let snapshot = ctx.data().player_stats.snapshot().await;
    let embeds = if snapshot.players.is_empty() {
        vec![no_data_embed()]
    } else if let Some(stat) = stat {
        stat_embeds(stat, &snapshot)
    } else {
        overview_embeds(&snapshot)
    };
    // Each part goes in its own message because the size limit covers all embeds in a message.
    for embed in embeds {
        ctx.send(CreateReply::default().ephemeral(true).embed(embed))
            .await?;
    }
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

/// Shows the best players of every statistic.
fn overview_embeds(snapshot: &StatsSnapshot) -> Vec<CreateEmbed> {
    let fields = LeaderboardStat::ALL
        .iter()
        .map(|stat| {
            let mut lines = ranking(*stat, snapshot);
            lines.truncate(OVERVIEW_ENTRIES);
            (stat.title(), lines.join("\n"))
        })
        .collect();
    let pages = split_by_length(fields, MAX_FIELDS_LENGTH, |(title, ranking)| {
        text_length(title) + text_length(ranking)
    });

    let page_count = pages.len();
    pages
        .into_iter()
        .enumerate()
        .map(|(index, fields)| {
            CreateEmbed::new()
                .title(page_title("🏆 All-Time Leaderboards", index, page_count))
                .description(update_time(snapshot))
                .fields(
                    fields
                        .into_iter()
                        .map(|(title, ranking)| (title, ranking, true)),
                )
                .color(COLOR)
                .footer(CreateEmbedFooter::new(
                    "Top 10 of each. Choose a stat in /leaderboard to see every player.",
                ))
        })
        .collect()
}

/// Shows every player for one statistic.
fn stat_embeds(stat: LeaderboardStat, snapshot: &StatsSnapshot) -> Vec<CreateEmbed> {
    let pages = split_by_length(ranking(stat, snapshot), MAX_LIST_LENGTH, |line| {
        text_length(line) + 1
    });

    let page_count = pages.len();
    pages
        .into_iter()
        .enumerate()
        .map(|(index, lines)| {
            CreateEmbed::new()
                .title(page_title(stat.title(), index, page_count))
                .description(format!("{}\n\n{}", lines.join("\n"), update_time(snapshot)))
                .color(COLOR)
                .footer(CreateEmbedFooter::new("All-time totals"))
        })
        .collect()
}

/// Returns one line per player, best first. Players at zero are listed last.
fn ranking(stat: LeaderboardStat, snapshot: &StatsSnapshot) -> Vec<String> {
    let mut ranked = snapshot
        .players
        .iter()
        .map(|player| (player.total(stat.key()), display_name(player)))
        .collect::<Vec<_>>();
    if ranked.iter().all(|(value, _)| *value == 0) {
        return vec!["Nobody yet".to_owned()];
    }

    ranked.sort_by_key(|(value, name)| (Reverse(*value), name.to_lowercase()));
    ranked
        .iter()
        .enumerate()
        .map(|(index, (value, name))| {
            format!("**{}.** `{name}` — {}", index + 1, stat.format(*value))
        })
        .collect()
}

fn split_by_length<T>(items: Vec<T>, limit: usize, length: impl Fn(&T) -> usize) -> Vec<Vec<T>> {
    let mut pages = vec![Vec::new()];
    let mut used = 0;
    for item in items {
        let item_length = length(&item);
        if used > 0 && used + item_length > limit {
            pages.push(Vec::new());
            used = 0;
        }
        used += item_length;
        pages.last_mut().expect("there is always a page").push(item);
    }
    pages
}

// Emoji can count as several characters, so measure the text the way Discord's clients do.
fn text_length(text: &str) -> usize {
    text.encode_utf16().count()
}

fn page_title(title: &str, index: usize, page_count: usize) -> String {
    if page_count == 1 {
        title.to_owned()
    } else {
        format!("{title} ({}/{page_count})", index + 1)
    }
}

fn update_time(snapshot: &StatsSnapshot) -> String {
    format!("Updated <t:{}:R>", snapshot.updated_at)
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
