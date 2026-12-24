use super::{lastseen, lastseen_embeds};
use crate::player_stats::{PlayerStats, StatsSnapshot};
use poise::serenity_prelude::CreateEmbed;
use serde_json::Value;
use std::collections::BTreeMap;

fn player(
    uuid: &str,
    name: &str,
    last_login: Option<u64>,
    last_logout: Option<u64>,
) -> PlayerStats {
    PlayerStats {
        uuid: uuid.to_owned(),
        name: Some(name.to_owned()),
        last_login,
        last_logout,
        totals: BTreeMap::new(),
    }
}

fn json(embed: CreateEmbed) -> Value {
    serde_json::to_value(embed).unwrap()
}

#[test]
fn activity_events_are_sorted_newest_first_and_include_at_most_two_per_player() {
    let embeds = lastseen_embeds(
        &StatsSnapshot {
            updated_at: 0,
            players: vec![
                player("a", "Alex", Some(100), Some(150)),
                player("b", "Steve", Some(200), None),
            ],
        },
        None,
    );

    let embed = json(embeds.into_iter().next().unwrap());
    let fields = embed["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[0]["name"], "<t:200:F>");
    assert_eq!(fields[0]["value"], "`Steve` logged in · <t:200:R>");
    assert_eq!(fields[1]["name"], "<t:150:F>");
    assert_eq!(fields[1]["value"], "`Alex` logged out · <t:150:R>");
    assert_eq!(fields[2]["name"], "<t:100:F>");
    assert_eq!(fields[2]["value"], "`Alex` logged in · <t:100:R>");
}

#[test]
fn no_activity_explains_when_data_will_appear() {
    let embeds = lastseen_embeds(&StatsSnapshot::default(), None);
    let embed = json(embeds.into_iter().next().unwrap());

    assert_eq!(embed["title"], "No player activity received yet");
    assert!(
        embed["description"]
            .as_str()
            .unwrap()
            .contains("server log")
    );
}

#[test]
fn player_filter_matches_case_insensitively() {
    let embeds = lastseen_embeds(
        &StatsSnapshot {
            updated_at: 0,
            players: vec![
                player("a", "Alex", Some(100), None),
                player("b", "Steve", Some(200), Some(210)),
            ],
        },
        Some("sTeVe"),
    );
    let embed = json(embeds.into_iter().next().unwrap());
    let fields = embed["fields"].as_array().unwrap();

    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0]["name"], "<t:210:F>");
    assert_eq!(fields[0]["value"], "`Steve` logged out · <t:210:R>");
    assert_eq!(fields[1]["name"], "<t:200:F>");
    assert_eq!(fields[1]["value"], "`Steve` logged in · <t:200:R>");
}

#[test]
fn unknown_player_filter_says_player_was_not_found() {
    let embeds = lastseen_embeds(&StatsSnapshot::default(), Some("Alex"));
    let embed = json(embeds.into_iter().next().unwrap());

    assert_eq!(embed["title"], "Player not found");
}

#[test]
fn command_is_registered_as_lastseen() {
    let command = lastseen();
    assert_eq!(command.name, "lastseen");
    assert!(!command.parameters[0].required);
}
