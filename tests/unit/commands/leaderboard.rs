use super::{LeaderboardStat, leaderboard_embed};
use crate::player_stats::{PlayerStats, StatsSnapshot};

fn player(name: Option<&str>, value: u64) -> PlayerStats {
    PlayerStats {
        uuid: "1a2b3c4d-0000-0000-0000-000000000000".to_owned(),
        name: name.map(str::to_owned),
        mob_kills: value,
        deaths: 0,
        walk_cm: value,
        play_ticks: value,
    }
}

fn description(stat: LeaderboardStat, players: Vec<PlayerStats>) -> String {
    let snapshot = StatsSnapshot {
        updated_at: 1_700_000_000,
        players,
    };
    let embed = serde_json::to_value(leaderboard_embed(stat, &snapshot)).unwrap();
    embed["description"].as_str().unwrap().to_owned()
}

#[test]
fn players_are_ranked_and_the_update_time_is_shown() {
    assert_eq!(
        description(
            LeaderboardStat::MobKills,
            vec![
                player(Some("Alex"), 189),
                player(Some("Steve"), 412),
                player(Some("Idle"), 0),
            ],
        ),
        "**1.** `Steve` — 412 kills\n**2.** `Alex` — 189 kills\n\nUpdated <t:1700000000:R>"
    );
}

#[test]
fn distance_and_play_time_use_readable_units() {
    assert!(
        description(
            LeaderboardStat::WalkKm,
            vec![player(Some("Alex"), 1_061_452)]
        )
        .starts_with("**1.** `Alex` — 10.61 km")
    );
    assert!(
        description(
            LeaderboardStat::PlayTicks,
            vec![player(Some("Alex"), 180_000)]
        )
        .starts_with("**1.** `Alex` — 2.50 hours")
    );
}

#[test]
fn a_stat_nobody_has_yet_says_so() {
    assert!(
        description(LeaderboardStat::Deaths, vec![player(Some("Alex"), 5)])
            .starts_with("No recorded stats yet.")
    );
}

#[test]
fn missing_data_explains_that_the_server_has_not_reported() {
    assert!(description(LeaderboardStat::Deaths, vec![]).contains("has not sent its stats"));
}

#[test]
fn players_without_a_name_show_a_short_id() {
    assert!(
        description(LeaderboardStat::MobKills, vec![player(None, 5)])
            .contains("`Unknown (1a2b3c4d)`")
    );
}

#[test]
fn a_full_leaderboard_stays_within_the_discord_limit() {
    let players = (1..=500)
        .map(|value| player(Some("SixteenCharName_"), value))
        .collect();
    let text = description(LeaderboardStat::PlayTicks, players);

    assert_eq!(text.matches("hours").count(), 20);
    assert!(text.chars().count() < 4096);
}

#[test]
fn command_is_registered_as_leaderboard() {
    assert_eq!(super::leaderboard().name, "leaderboard");
}
