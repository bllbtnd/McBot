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
}

mod delivery_feedback {
    use super::{MinecraftDelivery, delivery_summary};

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
}
