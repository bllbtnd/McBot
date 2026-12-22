use super::{LeaderboardStat, no_data_embed, overview_embed, stat_embed};
use crate::player_stats::{PlayerStats, StatsSnapshot};
use poise::{ChoiceParameter, serenity_prelude::CreateEmbed};
use serde_json::Value;
use std::collections::HashSet;

fn player(name: Option<&str>, value: u64) -> PlayerStats {
    PlayerStats {
        uuid: "1a2b3c4d-0000-0000-0000-000000000000".to_owned(),
        name: name.map(str::to_owned),
        totals: LeaderboardStat::ALL
            .iter()
            .map(|stat| (stat.key().to_owned(), value))
            .collect(),
    }
}

fn snapshot(players: Vec<PlayerStats>) -> StatsSnapshot {
    StatsSnapshot {
        updated_at: 1_700_000_000,
        players,
    }
}

fn json(embed: CreateEmbed) -> Value {
    serde_json::to_value(embed).unwrap()
}

fn description(stat: LeaderboardStat, players: Vec<PlayerStats>) -> String {
    json(stat_embed(stat, &snapshot(players)))["description"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn one_stat_ranks_players_and_shows_the_update_time() {
    assert_eq!(
        description(
            LeaderboardStat::MobKills,
            vec![
                player(Some("Alex"), 189),
                player(Some("Steve"), 1_234_567),
                player(Some("Idle"), 0),
            ],
        ),
        "**1.** `Steve` — 1,234,567\n**2.** `Alex` — 189\n\nUpdated <t:1700000000:R>"
    );
}

#[test]
fn overview_shows_the_top_three_of_every_stat() {
    let players = (1..=5)
        .map(|value| player(Some(&format!("Player{value}")), value))
        .collect();
    let embed = json(overview_embed(&snapshot(players)));
    let fields = embed["fields"].as_array().unwrap();

    assert_eq!(fields.len(), LeaderboardStat::ALL.len());
    for (field, stat) in fields.iter().zip(LeaderboardStat::ALL) {
        assert_eq!(field["name"], stat.title());
        let value = field["value"].as_str().unwrap();
        assert_eq!(value.lines().count(), 3);
        assert!(value.starts_with("**1.** `Player5`"));
    }
}

#[test]
fn units_are_readable() {
    let value = |stat, amount| description(stat, vec![player(Some("Alex"), amount)]);

    assert!(
        value(LeaderboardStat::DistanceWalked, 1_061_452).starts_with("**1.** `Alex` — 10.61 km")
    );
    assert!(value(LeaderboardStat::PlayTime, 180_000).starts_with("**1.** `Alex` — 2.5 h"));
    assert!(value(LeaderboardStat::DamageDealt, 20_000).starts_with("**1.** `Alex` — 1,000 ❤️"));
}

#[test]
fn a_stat_nobody_has_yet_says_so() {
    assert!(
        description(LeaderboardStat::Deaths, vec![player(Some("Alex"), 0)])
            .starts_with("Nobody yet")
    );
}

#[test]
fn missing_data_explains_that_the_server_has_not_reported() {
    let embed = json(no_data_embed());
    assert!(
        embed["description"]
            .as_str()
            .unwrap()
            .contains("has not sent its stats")
    );
}

#[test]
fn players_without_a_name_show_a_short_id() {
    assert!(
        description(LeaderboardStat::MobKills, vec![player(None, 5)])
            .contains("`Unknown (1a2b3c4d)`")
    );
}

#[test]
fn full_leaderboards_stay_within_the_discord_limits() {
    // Minecraft stores each stat as a 32-bit number, so a sum of several can be larger than this.
    let players = (0..500)
        .map(|index| player(None, u64::from(u32::MAX) * 100 - index))
        .collect::<Vec<_>>();
    let text = description(LeaderboardStat::PlayTime, players.clone());
    assert_eq!(text.matches("Unknown").count(), 20);
    assert!(text.chars().count() <= 4096);

    let embed = json(overview_embed(&snapshot(players)));
    let length = |value: &Value| value.as_str().unwrap().encode_utf16().count();
    let fields = embed["fields"].as_array().unwrap();
    assert!(fields.len() <= 25);
    assert!(fields.iter().all(|field| length(&field["value"]) <= 1024));
    let total = length(&embed["title"])
        + length(&embed["description"])
        + length(&embed["footer"]["text"])
        + fields
            .iter()
            .map(|field| length(&field["name"]) + length(&field["value"]))
            .sum::<usize>();
    assert!(total <= 6000, "the overview uses {total} characters");
}

#[test]
fn every_choice_is_listed_once_and_sent_by_the_script() {
    let script = include_str!("../../../scripts/minecraft-stats-sync.sh");
    let keys = LeaderboardStat::ALL.map(LeaderboardStat::key);

    assert_eq!(LeaderboardStat::list().len(), LeaderboardStat::ALL.len());
    assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len());
    for key in keys {
        assert!(
            script.contains(&format!(" {key}: ")),
            "script does not send {key}"
        );
    }
}

#[test]
fn command_is_registered_as_leaderboard() {
    let command = super::leaderboard();
    assert_eq!(command.name, "leaderboard");
    assert!(!command.parameters[0].required);
}
