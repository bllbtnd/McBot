use crate::{
    Error,
    bot::{Context, check_bot_channel},
};
use poise::serenity_prelude::{
    self as serenity, StatusCode,
    builder::{CreateEmbed, CreateEmbedAuthor, CreateMessage},
};

#[derive(Clone, Copy, Debug, poise::ChoiceParameter)]
enum AnnouncementColor {
    Gold,
    Aqua,
    Green,
    Red,
    Yellow,
    White,
    Gray,
}

impl AnnouncementColor {
    fn as_api_value(self) -> &'static str {
        match self {
            Self::Gold => "gold",
            Self::Aqua => "aqua",
            Self::Green => "green",
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::White => "white",
            Self::Gray => "gray",
        }
    }

    fn discord_color(self) -> serenity::Colour {
        match self {
            Self::Gold => serenity::Colour::from_rgb(255, 170, 0),
            Self::Aqua => serenity::Colour::from_rgb(85, 255, 255),
            Self::Green => serenity::Colour::from_rgb(85, 255, 85),
            Self::Red => serenity::Colour::from_rgb(255, 85, 85),
            Self::Yellow => serenity::Colour::from_rgb(255, 255, 85),
            Self::White => serenity::Colour::from_rgb(255, 255, 255),
            Self::Gray => serenity::Colour::from_rgb(170, 170, 170),
        }
    }
}

#[poise::command(
    slash_command,
    description_localized("en-US", "Post an announcement to Discord and Minecraft")
)]
pub async fn announce(
    ctx: Context<'_>,
    #[description = "Message to broadcast (up to 256 characters)"] message: String,
    #[description = "Optional: gold, aqua, green, red, yellow, white, or gray"] color: Option<
        AnnouncementColor,
    >,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let username = normalize_username(&ctx.author().name);
    if username.is_empty() {
        ctx.say("Your Discord username could not be used for the announcement.")
            .await?;
        return Ok(());
    }

    let message = normalize_message(&message);
    let character_count = message.chars().count();
    if !(1..=256).contains(&character_count) {
        ctx.say("The announcement must be between 1 and 256 characters after cleanup.")
            .await?;
        return Ok(());
    }

    let embed = announcement_embed(&username, &message, color);
    let discord_error = ctx
        .data()
        .announcements_channel_id
        .send_message(ctx.serenity_context(), CreateMessage::new().embed(embed))
        .await
        .err()
        .map(|error| error.to_string());

    if let Some(error) = &discord_error {
        eprintln!("Failed to post announcement to Discord: {error}");
    }

    let minecraft_result = match ctx
        .data()
        .trigger_app
        .announce(
            &username,
            &message,
            color.map(AnnouncementColor::as_api_value),
        )
        .await
    {
        Ok(reply) => minecraft_delivery_result(reply),
        Err(error) => MinecraftDelivery::Failed(format!("could not reach trigger app: {error}")),
    };

    ctx.say(delivery_summary(discord_error, minecraft_result))
        .await?;

    Ok(())
}

fn announcement_embed(
    username: &str,
    message: &str,
    color: Option<AnnouncementColor>,
) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .author(CreateEmbedAuthor::new(username))
        .description(message);
    if let Some(color) = color {
        embed = embed.color(color.discord_color());
    }
    embed
}

enum MinecraftDelivery {
    Sent,
    Offline,
    RconUnavailable,
    Failed(String),
}

fn minecraft_delivery_result(
    reply: crate::trigger_app::ApiReply<serde_json::Value>,
) -> MinecraftDelivery {
    match reply.status {
        StatusCode::OK => {
            if reply.data.as_ref().and_then(|body| body["ok"].as_bool()) == Some(true) {
                MinecraftDelivery::Sent
            } else {
                eprintln!("Trigger app returned 200 without ok: true for an announcement");
                MinecraftDelivery::Failed("trigger app returned an unexpected response".to_string())
            }
        }
        StatusCode::BAD_REQUEST => {
            MinecraftDelivery::Failed(format!("Minecraft rejected the message: {}", reply.message))
        }
        StatusCode::UNAUTHORIZED => MinecraftDelivery::Failed(
            "the trigger app rejected its API key; check TRIGGER_API_KEY".to_string(),
        ),
        StatusCode::CONFLICT => MinecraftDelivery::Offline,
        StatusCode::INTERNAL_SERVER_ERROR => MinecraftDelivery::Failed(
            "the trigger app is missing its RESTART_PASSWORD configuration".to_string(),
        ),
        StatusCode::SERVICE_UNAVAILABLE => MinecraftDelivery::RconUnavailable,
        status => {
            MinecraftDelivery::Failed(format!("trigger app returned {status}: {}", reply.message))
        }
    }
}

fn delivery_summary(discord_error: Option<String>, minecraft: MinecraftDelivery) -> String {
    match (discord_error, minecraft) {
        (None, MinecraftDelivery::Sent) => {
            "Your announcement was posted to Discord and sent to Minecraft.".to_string()
        }
        (None, MinecraftDelivery::Offline) => {
            "Your announcement was posted to Discord only; the Minecraft server is offline."
                .to_string()
        }
        (None, MinecraftDelivery::RconUnavailable) => {
            "Your announcement was posted to Discord only; Minecraft RCON is unavailable."
                .to_string()
        }
        (None, MinecraftDelivery::Failed(error)) => {
            format!("Your announcement was posted to Discord, but not to Minecraft: {error}.")
        }
        (Some(discord_error), MinecraftDelivery::Sent) => format!(
            "Your announcement was sent to Minecraft, but could not be posted to the Discord announcements channel: {discord_error}."
        ),
        (Some(discord_error), MinecraftDelivery::Offline) => format!(
            "The Minecraft server is offline, and the announcement could not be posted to the Discord announcements channel: {discord_error}."
        ),
        (Some(discord_error), MinecraftDelivery::RconUnavailable) => format!(
            "Minecraft RCON is unavailable, and the announcement could not be posted to the Discord announcements channel: {discord_error}."
        ),
        (Some(discord_error), MinecraftDelivery::Failed(minecraft_error)) => format!(
            "The announcement could not be posted to the Discord announcements channel ({discord_error}) or sent to Minecraft ({minecraft_error})."
        ),
    }
}

fn normalize_username(username: &str) -> String {
    username
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(32)
        .collect()
}

fn normalize_message(message: &str) -> String {
    let message = message
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>();

    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{
        AnnouncementColor, MinecraftDelivery, announcement_embed, delivery_summary,
        normalize_message, normalize_username,
    };

    #[test]
    fn announcement_text_is_cleaned_and_username_is_limited() {
        assert_eq!(
            normalize_message("  Hello\n Minecraft\t!  "),
            "Hello Minecraft !"
        );
        assert_eq!(normalize_message(" \n\t "), "");
        assert_eq!(normalize_username("  Alex\nTheBuilder  "), "AlexTheBuilder");
        assert_eq!(normalize_username(&"a".repeat(40)).chars().count(), 32);
    }

    #[test]
    fn offline_announcement_reports_discord_only_delivery() {
        assert_eq!(
            delivery_summary(None, MinecraftDelivery::Offline),
            "Your announcement was posted to Discord only; the Minecraft server is offline."
        );
    }

    #[test]
    fn rcon_failure_reports_discord_only_delivery() {
        assert_eq!(
            delivery_summary(None, MinecraftDelivery::RconUnavailable),
            "Your announcement was posted to Discord only; Minecraft RCON is unavailable."
        );
    }

    #[test]
    fn announcement_embed_uses_the_selected_color() {
        let embed = announcement_embed("Alex", "Hello", Some(AnnouncementColor::Aqua));
        let value = serde_json::to_value(embed).unwrap();

        assert_eq!(value["author"]["name"], "Alex");
        assert_eq!(value["description"], "Hello");
        assert_eq!(value["color"], 5636095);
    }
}
