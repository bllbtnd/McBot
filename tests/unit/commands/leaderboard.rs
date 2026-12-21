use super::{LeaderboardStat, leaderboard_embed};
use crate::trigger_app::{Leaderboard, LeaderboardEntry};

#[test]
fn leaderboard_embed_shows_rank_player_value_and_unit() {
    let embed = serde_json::to_value(leaderboard_embed(&Leaderboard {
        stat: "mob_kills".to_owned(),
        label: "Mob Kills".to_owned(),
        unit: "kills".to_owned(),
        entries: vec![
            LeaderboardEntry {
                player: "Steve".to_owned(),
                value: 412,
            },
            LeaderboardEntry {
                player: "Alex".to_owned(),
                value: 189,
            },
        ],
    }))
    .unwrap();

    assert_eq!(embed["title"], "🏆 Mob Kills");
    assert_eq!(
        embed["description"],
        "**1.** `Steve` — 412 kills\n**2.** `Alex` — 189 kills"
    );
    assert_eq!(embed["footer"]["text"], "Stat: mob_kills · kills");
}

#[test]
fn empty_leaderboard_explains_that_no_stats_are_recorded() {
    let embed = serde_json::to_value(leaderboard_embed(&Leaderboard {
        stat: "deaths".to_owned(),
        label: "Deaths".to_owned(),
        unit: "deaths".to_owned(),
        entries: vec![],
    }))
    .unwrap();

    assert_eq!(embed["description"], "No recorded stats yet.");
}

#[test]
fn play_ticks_are_converted_to_hours() {
    let embed = serde_json::to_value(leaderboard_embed(&Leaderboard {
        stat: "play_ticks".to_owned(),
        label: "Play Time".to_owned(),
        unit: "ticks".to_owned(),
        entries: vec![LeaderboardEntry {
            player: "Alex".to_owned(),
            value: 180_000,
        }],
    }))
    .unwrap();

    assert_eq!(embed["description"], "**1.** `Alex` — 2.50 hours");
    assert_eq!(embed["footer"]["text"], "Stat: play_ticks · hours");
}

#[test]
fn command_is_registered_as_leaderboard() {
    assert_eq!(super::leaderboard().name, "leaderboard");
}

#[test]
fn stat_choices_match_the_api_allowlist() {
    assert_eq!(LeaderboardStat::MobKills.key(), "mob_kills");
    assert_eq!(LeaderboardStat::Deaths.key(), "deaths");
    assert_eq!(LeaderboardStat::WalkKm.key(), "walk_km");
    assert_eq!(LeaderboardStat::PlayTicks.key(), "play_ticks");
}
