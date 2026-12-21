use super::{
    AnnouncementColor, AnnouncementInputError, MinecraftDelivery, classify_delivery,
    prepare_announcement,
};
use crate::trigger_app::ApiReply;
use poise::serenity_prelude::StatusCode;

#[test]
fn preparation_cleans_username_and_message() {
    let announcement = prepare_announcement("  Alex\nBuilder ", "  Hello\n Minecraft! ").unwrap();

    assert_eq!(announcement.username, "AlexBuilder");
    assert_eq!(announcement.message, "Hello Minecraft!");
}

#[test]
fn preparation_rejects_an_unusable_username() {
    assert_eq!(
        prepare_announcement("\n\t", "Hello"),
        Err(AnnouncementInputError::InvalidUsername)
    );
}

#[test]
fn preparation_checks_message_length_after_cleanup() {
    assert_eq!(
        prepare_announcement("Alex", " \n\t "),
        Err(AnnouncementInputError::InvalidMessageLength)
    );
    assert_eq!(
        prepare_announcement("Alex", &"a".repeat(257)),
        Err(AnnouncementInputError::InvalidMessageLength)
    );
    assert!(prepare_announcement("Alex", &"a".repeat(256)).is_ok());
}

#[test]
fn each_announcement_color_has_an_api_value() {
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
fn delivery_statuses_become_clear_business_results() {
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
        let result = classify_delivery(reply);
        let description = match result {
            MinecraftDelivery::Sent => "sent".to_string(),
            MinecraftDelivery::Offline => "offline".to_string(),
            MinecraftDelivery::RconUnavailable => "RCON unavailable".to_string(),
            MinecraftDelivery::Failed(error) => error,
        };
        assert!(
            description.contains(expected_part),
            "result {description:?} did not contain {expected_part:?}"
        );
    }
}
