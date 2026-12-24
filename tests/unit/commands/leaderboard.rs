use super::{LeaderboardStat, no_data_embed, overview_embeds, stat_embeds, text_length};
use crate::player_stats::{PlayerStats, StatsSnapshot};
use poise::{ChoiceParameter, serenity_prelude::CreateEmbed};
use serde_json::Value;
use std::collections::HashSet;

fn player(name: Option<&str>, value: u64) -> PlayerStats {
    PlayerStats {
        uuid: "1a2b3c4d-0000-0000-0000-000000000000".to_owned(),
        name: name.map(str::to_owned),
        last_login: None,
        last_logout: None,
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
    let mut embeds = stat_embeds(stat, &snapshot(players));
    assert_eq!(embeds.len(), 1);
    json(embeds.remove(0))["description"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn length(value: &Value) -> usize {
    text_length(value.as_str().unwrap())
}

#[test]
fn one_stat_lists_every_player_and_the_update_time() {
    assert_eq!(
        description(
            LeaderboardStat::MobKills,
            vec![
                player(Some("Idle"), 0),
                player(Some("Alex"), 189),
                player(Some("Steve"), 1_234_567),
            ],
        ),
        "**1.** `Steve` — 1,234,567\n**2.** `Alex` — 189\n**3.** `Idle` — 0\n\nUpdated <t:1700000000:R>"
    );
}

#[test]
fn overview_shows_the_top_ten_of_every_stat() {
    let players = (1..=12)
        .map(|value| player(Some(&format!("Player{value}")), value))
        .collect();
    let mut embeds = overview_embeds(&snapshot(players));
    assert_eq!(embeds.len(), 1);
    let embed = json(embeds.remove(0));
    let fields = embed["fields"].as_array().unwrap();

    assert_eq!(embed["title"], "🏆 All-Time Leaderboards");
    assert_eq!(fields.len(), LeaderboardStat::ALL.len());
    for (field, stat) in fields.iter().zip(LeaderboardStat::ALL) {
        assert_eq!(field["name"], stat.title());
        let value = field["value"].as_str().unwrap();
        assert_eq!(value.lines().count(), 10);
        assert!(value.starts_with("**1.** `Player12`"));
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
fn large_leaderboards_are_split_within_the_discord_limits() {
    // Minecraft stores each stat as a 32-bit number, so a sum of several can be larger than this.
    let players = (0..500)
        .map(|index| player(None, u64::from(u32::MAX) * 100 - index))
        .collect::<Vec<_>>();
    let snapshot = snapshot(players);

    let pages = stat_embeds(LeaderboardStat::PlayTime, &snapshot)
        .into_iter()
        .map(json)
        .collect::<Vec<_>>();
    let listed = pages
        .iter()
        .map(|page| {
            page["description"]
                .as_str()
                .unwrap()
                .matches("Unknown")
                .count()
        })
        .sum::<usize>();
    assert_eq!(listed, 500);
    assert!(
        pages
            .iter()
            .all(|page| length(&page["description"]) <= 4096)
    );
    assert_eq!(
        pages[0]["title"],
        format!("⏱️ Play Time (1/{})", pages.len())
    );

    let pages = overview_embeds(&snapshot)
        .into_iter()
        .map(json)
        .collect::<Vec<_>>();
    assert!(pages.len() > 1);
    let mut field_count = 0;
    for page in &pages {
        let fields = page["fields"].as_array().unwrap();
        field_count += fields.len();
        assert!(fields.len() <= 25);
        assert!(fields.iter().all(|field| length(&field["value"]) <= 1024));
        let total = length(&page["title"])
            + length(&page["description"])
            + length(&page["footer"]["text"])
            + fields
                .iter()
                .map(|field| length(&field["name"]) + length(&field["value"]))
                .sum::<usize>();
        assert!(total <= 6000, "a page uses {total} characters");
    }
    assert_eq!(field_count, LeaderboardStat::ALL.len());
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
