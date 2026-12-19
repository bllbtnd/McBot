use super::{
    AnnouncementColor, MinecraftDelivery, announcement_embed, delivery_receipt, normalize_message,
    normalize_username,
};

mod text_cleanup {
    use super::{normalize_message, normalize_username};

    #[test]
    fn message_replaces_newlines_and_collapses_whitespace() {
        assert_eq!(
            normalize_message("  Hello\n Minecraft\t!  "),
            "Hello Minecraft !"
        );
    }

    #[test]
    fn message_containing_only_whitespace_becomes_empty() {
        assert_eq!(normalize_message(" \n\t "), "");
    }

    #[test]
    fn username_trims_and_removes_control_characters() {
        assert_eq!(normalize_username("  Alex\nTheBuilder  "), "AlexTheBuilder");
    }

    #[test]
    fn username_is_limited_to_32_characters() {
        assert_eq!(normalize_username(&"a".repeat(40)).chars().count(), 32);
    }

    #[test]
    fn username_without_visible_characters_becomes_empty() {
        assert_eq!(normalize_username("\n\t"), "");
    }
}

mod delivery_feedback {
    use super::super::minecraft_delivery_result;
    use super::{MinecraftDelivery, delivery_receipt};
    use crate::trigger_app::ApiReply;
    use poise::serenity_prelude::StatusCode;

    #[test]
    fn preview_is_private_and_terminal_replies_remove_controls() {
        use super::super::{closed_reply, preview};
        use poise::serenity_prelude::ChannelId;
        let draft = preview("Alex", "Hello", None, ChannelId::new(42));
        assert_eq!(draft.ephemeral, Some(true));
        let embed = serde_json::to_value(&draft.embeds[0]).unwrap();
        assert_eq!(embed["description"], "Hello");
        assert_eq!(embed["fields"][0]["value"], "<#42> · Minecraft chat");
        let row = serde_json::to_value(&draft.components.unwrap()[0]).unwrap();
        for (i, id) in ["announce_send", "announce_edit", "announce_cancel"]
            .iter()
            .enumerate()
        {
            assert_eq!(row["components"][i]["custom_id"], *id);
        }
        assert_eq!(row["components"][0]["label"], "Send");
        let receipt = closed_reply(delivery_receipt(true, MinecraftDelivery::Sent));
        assert_eq!(receipt.ephemeral, Some(true));
        assert!(receipt.components.unwrap().is_empty());
    }

    #[test]
    fn receipt_tracks_both_destinations_and_omits_internal_errors() {
        for discord_ok in [true, false] {
            for (minecraft, expected) in [
                (MinecraftDelivery::Sent, "Sent"),
                (MinecraftDelivery::Offline, "Skipped · Server offline"),
                (
                    MinecraftDelivery::RconUnavailable,
                    "Unavailable · RCON disconnected",
                ),
                (
                    MinecraftDelivery::Failed("internal error".to_owned()),
                    "Delivery failed",
                ),
            ] {
                let embed = serde_json::to_value(delivery_receipt(discord_ok, minecraft)).unwrap();
                assert_eq!(
                    embed["fields"][0]["value"],
                    if discord_ok { "Posted" } else { "Post failed" }
                );
                assert_eq!(embed["fields"][1]["value"], expected);
                assert!(!embed.to_string().contains("internal error"));
                let title = match (discord_ok, expected == "Sent") {
                    (true, true) => "Announcement sent",
                    (false, false) => "Delivery failed",
                    _ => "Partially delivered",
                };
                assert_eq!(embed["title"], title);
            }
        }
    }

    #[test]
    fn maps_trigger_app_statuses_to_delivery_messages() {
        let cases = [
            (
                StatusCode::OK,
                Some(serde_json::json!({"ok": true})),
                "reason",
                "sent",
            ),
            (
                StatusCode::OK,
                Some(serde_json::json!({"ok": false})),
                "reason",
                "unexpected response",
            ),
            (
                StatusCode::BAD_REQUEST,
                None,
                "bad message",
                "Minecraft rejected the message: bad message",
            ),
            (
                StatusCode::UNAUTHORIZED,
                None,
                "ignored",
                "check TRIGGER_API_KEY",
            ),
            (StatusCode::CONFLICT, None, "ignored", "offline"),
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                None,
                "ignored",
                "missing its RESTART_PASSWORD",
            ),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                None,
                "ignored",
                "RCON unavailable",
            ),
            (
                StatusCode::IM_A_TEAPOT,
                None,
                "try again",
                "trigger app returned 418",
            ),
        ];

        for (status, data, message, expected_part) in cases {
            let reply = ApiReply {
                status,
                data,
                message: message.to_string(),
            };
            let response = match minecraft_delivery_result(reply) {
                MinecraftDelivery::Sent => "sent".to_string(),
                MinecraftDelivery::Offline => "offline".to_string(),
                MinecraftDelivery::RconUnavailable => "RCON unavailable".to_string(),
                MinecraftDelivery::Failed(error) => error,
            };
            assert!(
                response.contains(expected_part),
                "response {response:?} did not contain {expected_part:?}"
            );
        }
    }
}

mod discord_formatting {
    use super::{AnnouncementColor, announcement_embed};

    #[test]
    fn embed_shows_the_username_message_and_selected_color() {
        let embed = announcement_embed("Alex", "Hello", Some(AnnouncementColor::Aqua));
        let value = serde_json::to_value(embed).unwrap();

        assert_eq!(value["author"]["name"], "Alex");
        assert_eq!(value["description"], "Hello");
        assert_eq!(value["color"], 5636095);
    }

    #[test]
    fn every_announcement_color_has_the_expected_api_value() {
        let colors = [
            (AnnouncementColor::Gold, "gold"),
            (AnnouncementColor::Aqua, "aqua"),
            (AnnouncementColor::Green, "green"),
            (AnnouncementColor::Red, "red"),
            (AnnouncementColor::Yellow, "yellow"),
            (AnnouncementColor::White, "white"),
            (AnnouncementColor::Gray, "gray"),
        ];

        for (color, expected) in colors {
            assert_eq!(color.as_api_value(), expected);
        }
    }

    #[test]
    fn embed_without_a_color_does_not_set_one() {
        let embed = serde_json::to_value(announcement_embed("Alex", "Hello", None)).unwrap();

        assert!(embed.get("color").is_none());
    }
}
