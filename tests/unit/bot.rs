use super::{build_command_guide, should_delete_message};
use crate::commands;
use poise::serenity_prelude::{ChannelId, UserId};

#[test]
fn cleanup_targets_only_non_bot_messages_in_the_bot_channel() {
    let bot_channel_id = ChannelId::new(123);

    assert!(should_delete_message(bot_channel_id, bot_channel_id, false));
    assert!(!should_delete_message(bot_channel_id, bot_channel_id, true));
    assert!(!should_delete_message(
        ChannelId::new(456),
        bot_channel_id,
        false
    ));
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
