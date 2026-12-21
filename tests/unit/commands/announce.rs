use super::{AnnouncementColorChoice, announcement_embed, delivery_receipt};
use crate::services::announcement::MinecraftDelivery;

mod delivery_feedback {
    use super::{MinecraftDelivery, delivery_receipt};

    #[test]
    fn preview_is_private_and_terminal_replies_remove_controls() {
        use super::super::{closed_reply, preview};
        use poise::serenity_prelude::ChannelId;
        let draft = preview("Alex", "Hello", None, ChannelId::new(42));
        assert_eq!(draft.ephemeral, Some(true));
        let embed = serde_json::to_value(&draft.embeds[0]).unwrap();
        assert_eq!(embed["description"], "Hello");
        assert_eq!(embed["fields"][0]["value"], "<#42> · Minecraft chat");
        assert!(
            embed["footer"]["text"]
                .as_str()
                .unwrap()
                .contains("Discord post deleted after 24 hours")
        );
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
}

mod discord_formatting {
    use super::{AnnouncementColorChoice, announcement_embed};

    #[test]
    fn embed_shows_the_username_message_and_selected_color() {
        let embed = announcement_embed("Alex", "Hello", Some(AnnouncementColorChoice::Aqua));
        let value = serde_json::to_value(embed).unwrap();

        assert_eq!(value["author"]["name"], "Alex");
        assert_eq!(value["description"], "Hello");
        assert_eq!(value["color"], 5636095);
        assert_eq!(
            value["footer"]["text"],
            "This announcement is automatically deleted from Discord after 24 hours."
        );
    }

    #[test]
    fn embed_without_a_color_does_not_set_one() {
        let embed = serde_json::to_value(announcement_embed("Alex", "Hello", None)).unwrap();

        assert!(embed.get("color").is_none());
    }
}
