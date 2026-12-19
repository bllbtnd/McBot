use super::{player_list, status_embed};
use serde_json::{Value, json};

fn card(data: Value) -> Value {
    let status = serde_json::from_value(data).unwrap();
    serde_json::to_value(status_embed(Some(&status))).unwrap()
}

#[test]
fn displays_online_players_and_latency() {
    let embed = card(json!({
        "online": true,
        "latencyMs": 12,
        "players": ["Alex", "Sam_1"],
    }));
    assert_eq!(embed["title"], "🟢 Minecraft · Online");
    let fields = &embed["fields"];
    assert_eq!(fields[0]["value"], "2");
    assert_eq!(fields[1]["value"], "12 ms");
    assert_eq!(fields[2]["value"], "`Alex`, `Sam_1`");
    assert!(embed["timestamp"].is_string());
}

#[test]
fn missing_latency_is_distinct_from_zero() {
    let embed = card(json!({"online": true, "players": []}));
    let fields = &embed["fields"];
    assert_eq!(fields[0]["value"], "0");
    assert_eq!(fields[1]["value"], "—");
    assert!(fields[2]["value"].as_str().unwrap().contains("Nobody"));
    let embed = card(json!({"online": true, "players": [], "latencyMs": 0}));
    assert_eq!(embed["fields"][1]["value"], "0 ms");
}

#[test]
fn distinguishes_offline_from_failed_checks_and_hides_stale_data() {
    let offline = card(json!({"online": false, "players": ["Alex"]}));
    let failed = serde_json::to_value(status_embed(None)).unwrap();
    assert_eq!(offline["title"], "🔴 Minecraft · Offline");
    assert_eq!(failed["title"], "🟠 Minecraft · Status unavailable");
    assert!(!offline.to_string().contains("Alex"));
}

#[test]
fn large_rosters_fit_in_one_field() {
    let roster = player_list(&vec!["Steve".into(); 200]);
    assert!(roster.len() <= 1024);
    assert!(roster.ends_with("more"));
    assert_eq!(roster.matches("Steve").count(), 110);
    assert!(roster.contains("90 more"));
}

#[test]
fn refresh_button_is_disabled_while_checking() {
    for busy in [false, true] {
        let row = serde_json::to_value(super::refresh_row(busy)).unwrap();
        let button = &row[0]["components"][0];
        assert_eq!(button["custom_id"], "status:refresh");
        assert_eq!(button["disabled"], busy);
    }
}
