//! Displays Minecraft scoreboard stats from the trigger app.

use crate::{
    Error,
    bot::{Context, check_bot_channel},
    trigger_app::Leaderboard,
};
use poise::{
    CreateReply,
    serenity_prelude::{CreateEmbed, CreateEmbedFooter},
};
use reqwest::StatusCode;

const TICKS_PER_HOUR: f64 = 72_000.0;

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
    fn key(self) -> &'static str {
        match self {
            Self::MobKills => "mob_kills",
            Self::Deaths => "deaths",
            Self::WalkKm => "walk_km",
            Self::PlayTicks => "play_ticks",
        }
    }
}

#[poise::command(
    slash_command,
    description_localized("en-US", "Show the Minecraft scoreboard leaderboard")
)]
pub async fn leaderboard(
    ctx: Context<'_>,
    #[description = "Statistic to rank by (defaults to mob kills)"] stat: Option<LeaderboardStat>,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let stat = stat.unwrap_or(LeaderboardStat::MobKills).key();
    let reply = ctx.data().trigger_app.leaderboard(stat).await?;
    let embed = match (reply.status, reply.data) {
        (StatusCode::OK, Some(leaderboard)) => leaderboard_embed(&leaderboard),
        (StatusCode::CONFLICT, _) => error_embed(
            "Minecraft server offline",
            "The server is offline. Try again after it comes online.",
        ),
        (StatusCode::UNAUTHORIZED, _) => error_embed(
            "Leaderboard authorization failed",
            "The trigger app did not authorize this request. Contact a server admin.",
        ),
        (_, _) => error_embed(
            "Leaderboard unavailable",
            &format!("The leaderboard request failed: {}", reply.message),
        ),
    };

    ctx.send(CreateReply::default().ephemeral(true).embed(embed))
        .await?;
    Ok(())
}

fn leaderboard_embed(leaderboard: &Leaderboard) -> CreateEmbed {
    let unit = if leaderboard.stat == "play_ticks" {
        "hours"
    } else {
        &leaderboard.unit
    };
    let entries = if leaderboard.entries.is_empty() {
        "No recorded stats yet.".to_owned()
    } else {
        leaderboard
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                format!(
                    "**{}.** `{}` — {}",
                    index + 1,
                    entry.player.replace('`', "'"),
                    leaderboard_value(&leaderboard.stat, entry.value, &leaderboard.unit)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    CreateEmbed::new()
        .title(format!("🏆 {}", leaderboard.label))
        .description(entries)
        .color(0xf4af49)
        .footer(CreateEmbedFooter::new(format!(
            "Stat: {} · {}",
            leaderboard.stat, unit
        )))
}

fn leaderboard_value(stat: &str, value: i64, unit: &str) -> String {
    if stat == "play_ticks" {
        format!("{:.2} hours", value as f64 / TICKS_PER_HOUR)
    } else {
        format!("{value} {unit}")
    }
}

fn error_embed(title: &str, description: &str) -> CreateEmbed {
    CreateEmbed::new()
        .title(title)
        .description(description)
        .color(0xee6268)
}

#[cfg(test)]
#[path = "../../tests/unit/commands/leaderboard.rs"]
mod tests;
