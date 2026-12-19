use super::{
    AnnouncementColor, MinecraftDelivery, announcement_embed, delivery_summary, normalize_message,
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
    use super::{MinecraftDelivery, delivery_summary};
    use crate::trigger_app::ApiReply;
    use poise::serenity_prelude::StatusCode;

    #[test]
    fn offline_server_reports_that_only_discord_received_the_announcement() {
        assert_eq!(
            delivery_summary(None, MinecraftDelivery::Offline),
            "Your announcement was posted to Discord only; the Minecraft server is offline."
        );
    }

    #[test]
    fn unavailable_rcon_reports_that_only_discord_received_the_announcement() {
        assert_eq!(
            delivery_summary(None, MinecraftDelivery::RconUnavailable),
            "Your announcement was posted to Discord only; Minecraft RCON is unavailable."
        );
    }

    #[test]
    fn reports_all_delivery_outcomes_when_discord_also_fails() {
        let discord_error = "missing permission";
        let outcomes = [
            (
                MinecraftDelivery::Sent,
                "Your announcement was sent to Minecraft, but could not be posted to the Discord announcements channel: missing permission.",
            ),
            (
                MinecraftDelivery::Offline,
                "The Minecraft server is offline, and the announcement could not be posted to the Discord announcements channel: missing permission.",
            ),
            (
                MinecraftDelivery::RconUnavailable,
                "Minecraft RCON is unavailable, and the announcement could not be posted to the Discord announcements channel: missing permission.",
            ),
            (
                MinecraftDelivery::Failed("bad request".to_string()),
                "The announcement could not be posted to the Discord announcements channel (missing permission) or sent to Minecraft (bad request).",
            ),
        ];

        for (outcome, expected) in outcomes {
            assert_eq!(
                delivery_summary(Some(discord_error.to_string()), outcome),
                expected
            );
        }
    }

    #[test]
    fn maps_trigger_app_statuses_to_delivery_messages() {
        let cases = [
            (
                StatusCode::OK,
                Some(serde_json::json!({"ok": true})),
                "reason",
                "Your announcement was posted to Discord and sent to Minecraft.",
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
            (
                StatusCode::CONFLICT,
                None,
                "ignored",
                "Minecraft server is offline",
            ),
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
                "Minecraft RCON is unavailable",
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
            let response = delivery_summary(None, minecraft_delivery_result(reply));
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
