use super::Config;
use std::{collections::HashMap, env};

fn config_from_values(values: &[(&str, &str)]) -> Result<Config, crate::Error> {
    let values = values
        .iter()
        .map(|(name, value)| (*name, (*value).to_string()))
        .collect::<HashMap<_, _>>();

    Config::from_lookup(|name| values.get(name).cloned().ok_or(env::VarError::NotPresent))
}

const REQUIRED_VALUES: &[(&str, &str)] = &[
    ("DISCORD_TOKEN", "discord-token"),
    ("TRIGGER_APP_URL", "https://trigger.example"),
    ("TRIGGER_API_KEY", "trigger-key"),
    ("BOT_CHANNEL_ID", "123"),
    ("ANNOUNCEMENTS_CHANNEL_ID", "456"),
    ("HOTLINE_CHANNEL_ID", "789"),
];

#[test]
fn loads_required_values_and_leaves_optional_ids_empty() {
    let config = config_from_values(REQUIRED_VALUES).unwrap();

    assert_eq!(config.discord_token, "discord-token");
    assert_eq!(config.trigger_app_url, "https://trigger.example");
    assert_eq!(config.trigger_api_key, "trigger-key");
    assert_eq!(config.bot_channel_id, 123);
    assert_eq!(config.announcements_channel_id, 456);
    assert_eq!(config.hotline_channel_id, 789);
    assert_eq!(config.bot_info_message_id, None);
    assert_eq!(config.guild_id, None);
    assert_eq!(config.stats_sync_key, None);
    assert_eq!(config.stats_sync_port, 8080);
}

#[test]
fn loads_optional_ids_when_present() {
    let mut values = REQUIRED_VALUES.to_vec();
    values.extend([("BOT_INFO_MESSAGE_ID", "789"), ("GUILD_ID", "101112")]);

    let config = config_from_values(&values).unwrap();

    assert_eq!(config.bot_info_message_id, Some(789));
    assert_eq!(config.guild_id, Some(101112));
}

#[test]
fn reports_the_name_of_a_missing_required_value() {
    let error = config_from_values(&REQUIRED_VALUES[..5]).err().unwrap();

    assert!(error.to_string().contains("HOTLINE_CHANNEL_ID"));
}

#[test]
fn rejects_invalid_channel_and_optional_ids() {
    let mut invalid_channel = REQUIRED_VALUES.to_vec();
    invalid_channel[3] = ("BOT_CHANNEL_ID", "not-a-number");
    assert!(config_from_values(&invalid_channel).is_err());

    let mut invalid_optional = REQUIRED_VALUES.to_vec();
    invalid_optional.push(("GUILD_ID", "not-a-number"));
    assert!(config_from_values(&invalid_optional).is_err());
}

#[test]
fn loads_stats_sync_settings_and_treats_a_blank_key_as_missing() {
    let mut values = REQUIRED_VALUES.to_vec();
    values.extend([
        ("STATS_SYNC_KEY", " stats-key\n"),
        ("STATS_SYNC_PORT", "9000"),
    ]);
    let config = config_from_values(&values).unwrap();
    assert_eq!(config.stats_sync_key.as_deref(), Some("stats-key"));
    assert_eq!(config.stats_sync_port, 9000);

    let mut blank_key = REQUIRED_VALUES.to_vec();
    blank_key.push(("STATS_SYNC_KEY", " "));
    assert_eq!(config_from_values(&blank_key).unwrap().stats_sync_key, None);

    let mut invalid_port = REQUIRED_VALUES.to_vec();
    invalid_port.push(("STATS_SYNC_PORT", "70000"));
    assert!(config_from_values(&invalid_port).is_err());
}
