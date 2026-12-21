use super::{build_command_guide, message_cleanup_delay};
use crate::commands;
use poise::serenity_prelude::{ChannelId, UserId};
use std::time::Duration;

#[test]
fn bot_channel_messages_are_deleted_only_when_the_author_is_not_a_bot() {
    let bot_channel_id = ChannelId::new(123);
    let announcement_channel_id = ChannelId::new(789);

    assert_eq!(
        message_cleanup_delay(
            bot_channel_id,
            bot_channel_id,
            announcement_channel_id,
            false
        ),
        Some(Duration::from_secs(60))
    );
    assert_eq!(
        message_cleanup_delay(
            bot_channel_id,
            bot_channel_id,
            announcement_channel_id,
            true
        ),
        None
    );
}

#[test]
fn all_announcement_channel_messages_are_deleted_after_one_day() {
    let bot_channel_id = ChannelId::new(123);
    let announcement_channel_id = ChannelId::new(789);

    for author_is_bot in [false, true] {
        assert_eq!(
            message_cleanup_delay(
                announcement_channel_id,
                bot_channel_id,
                announcement_channel_id,
                author_is_bot
            ),
            Some(Duration::from_secs(24 * 60 * 60))
        );
    }

    assert_eq!(
        message_cleanup_delay(
            ChannelId::new(456),
            bot_channel_id,
            announcement_channel_id,
            false
        ),
        None
    );
}

#[test]
fn bot_channel_cleanup_takes_precedence_if_channels_match() {
    let shared_channel_id = ChannelId::new(123);

    assert_eq!(
        message_cleanup_delay(
            shared_channel_id,
            shared_channel_id,
            shared_channel_id,
            false
        ),
        Some(Duration::from_secs(60))
    );
    assert_eq!(
        message_cleanup_delay(
            shared_channel_id,
            shared_channel_id,
            shared_channel_id,
            true
        ),
        Some(Duration::from_secs(24 * 60 * 60))
    );
}

#[test]
fn other_channels_are_not_cleaned_up() {
    assert_eq!(
        message_cleanup_delay(
            ChannelId::new(456),
            ChannelId::new(123),
            ChannelId::new(789),
            false
        ),
        None
    );
}

#[test]
fn command_guide_lists_slash_commands_and_their_arguments() {
    let guide = build_command_guide(
        &[
            commands::help(),
            commands::status(),
            commands::locations(),
            commands::add_location(),
        ],
        ChannelId::new(123),
        "McBot",
        UserId::new(456),
        "https://example.com/avatar.png",
        1_700_000_000,
        "This server",
    );
    let guide = serde_json::to_value(guide).unwrap();

    assert_eq!(guide["title"], "⛏️ Minecraft Server Bot | Command Guide");
    assert!(guide["description"].as_str().unwrap().contains("<#123>"));
    assert!(
        guide["fields"][0]["value"]
            .as_str()
            .unwrap()
            .contains("McBot")
    );
    assert!(
        guide["fields"][1]["value"]
            .as_str()
            .unwrap()
            .contains("Slash commands: **4**")
    );
    assert!(
        guide["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|field| field["name"] == "/locations"
                && field["value"].as_str().unwrap().contains("[dimension]"))
    );
    assert!(guide["fields"].as_array().unwrap().iter().any(|field| {
        field["name"] == "/add-location"
            && field["value"]
                .as_str()
                .unwrap()
                .contains("<name> <x> <y> <z> <dimension>")
    }));
}
