use crate::{
    Error,
    bot::{Context, check_bot_channel},
};
use poise::serenity_prelude::{
    self as serenity, ButtonStyle, ComponentInteractionCollector, CreateActionRow, CreateButton,
    CreateEmbedFooter, CreateInteractionResponse, CreateInteractionResponseMessage,
    ModalInteractionCollector, StatusCode,
    builder::{CreateEmbed, CreateEmbedAuthor, CreateMessage},
};
use poise::{CreateReply, Modal};
use std::time::{Duration, Instant};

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
    description_localized("en-US", "Preview and send an announcement to Discord and Minecraft")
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

    let channel = ctx.data().announcements_channel_id;
    let draft = |text: &str| preview(&username, text, color, channel);
    let mut message = message;
    let reply = ctx.send(draft(&message)).await?;
    let id = reply.message().await?.id;
    let deadline = Instant::now() + Duration::from_secs(180);
    let discord = ctx.serenity_context();
    let mut modal_id: Option<String> = None;

    // Closing a modal emits no event. Keep listening for the original buttons too.
    let cancelled = loop {
        let buttons = ComponentInteractionCollector::new(&discord.shard)
            .author_id(ctx.author().id)
            .message_id(id);
        let edits = ModalInteractionCollector::new(&discord.shard)
            .author_id(ctx.author().id)
            .custom_ids(modal_id.clone().into_iter().collect());
        tokio::select! {
            _ = tokio::time::sleep_until(deadline.into()) => break Some("Preview expired"),
            Some(click) = buttons.next() => {
                if click.data.custom_id == "announce_edit" {
                    let key = click.id.to_string();
                    let form = EditAnnouncement { message: message.clone() };
                    click.create_response(discord, EditAnnouncement::create(Some(form), key.clone())).await?;
                    modal_id = Some(key);
                    continue;
                }
                click.create_response(discord, CreateInteractionResponse::Acknowledge).await?;
                if click.data.custom_id == "announce_send" {
                    break None;
                }
                break Some("Announcement cancelled");
            }
            Some(edit) = edits.next(), if modal_id.is_some() => {
                modal_id = None;
                let edited = normalize_message(&EditAnnouncement::parse(edit.data.clone())?.message);
                if !(1..=256).contains(&edited.chars().count()) {
                    // Keep the previous draft and preview open; only reject this edit.
                    let warning = CreateInteractionResponseMessage::new()
                        .ephemeral(true)
                        .content("Edit ignored · The message must be 1–256 characters after cleanup. Your previous draft is unchanged.");
                    edit.create_response(discord, CreateInteractionResponse::Message(warning)).await?;
                    continue;
                }
                edit.create_response(discord, CreateInteractionResponse::Acknowledge).await?;
                message = edited;
                reply.edit(ctx, draft(&message)).await?;
            }
        }
    };
    if let Some(reason) = cancelled {
        let notice = CreateEmbed::new()
            .title(reason)
            .description("Nothing was sent.");
        reply.edit(ctx, closed_reply(notice)).await?;
        return Ok(());
    }
    let progress = CreateEmbed::new().title("Sending announcement…");
    reply.edit(ctx, closed_reply(progress)).await?;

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

    let receipt = delivery_receipt(discord_error.is_none(), minecraft_result);
    reply.edit(ctx, closed_reply(receipt)).await?;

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

#[derive(poise::Modal)]
#[name = "Edit announcement"]
struct EditAnnouncement {
    #[name = "Message"]
    #[max_length = 256]
    #[paragraph]
    message: String,
}

fn preview(
    username: &str,
    message: &str,
    color: Option<AnnouncementColor>,
    channel: serenity::ChannelId,
) -> CreateReply {
    let embed = announcement_embed(username, message, color)
        .title("Announcement preview")
        .field(
            "Destinations",
            format!("<#{channel}> · Minecraft chat"),
            false,
        )
        .footer(CreateEmbedFooter::new(
            "Expires after 3 minutes · Discord still receives the post if Minecraft is offline",
        ));
    CreateReply::default()
        .ephemeral(true)
        .embed(embed)
        .components(vec![CreateActionRow::Buttons(vec![
            CreateButton::new("announce_send")
                .label("Send to both")
                .style(ButtonStyle::Primary),
            CreateButton::new("announce_edit")
                .label("Edit")
                .style(ButtonStyle::Secondary),
            CreateButton::new("announce_cancel")
                .label("Cancel")
                .style(ButtonStyle::Secondary),
        ])])
}

fn closed_reply(embed: CreateEmbed) -> CreateReply {
    CreateReply::default()
        .ephemeral(true)
        .embed(embed)
        .components(vec![])
}

fn delivery_receipt(discord_ok: bool, minecraft: MinecraftDelivery) -> CreateEmbed {
    let minecraft_ok = matches!(minecraft, MinecraftDelivery::Sent);
    let (title, color) = match (discord_ok, minecraft_ok) {
        (true, true) => ("Announcement sent", 0x50cc89),
        (false, false) => ("Delivery failed", 0xee6268),
        _ => ("Partially delivered", 0xf4af49),
    };
    let result = match minecraft {
        MinecraftDelivery::Sent => "Sent",
        MinecraftDelivery::Offline => "Skipped · Server offline",
        MinecraftDelivery::RconUnavailable => "Unavailable · RCON disconnected",
        MinecraftDelivery::Failed(error) => {
            eprintln!("Minecraft announcement failed: {error}");
            "Delivery failed"
        }
    };
    CreateEmbed::new()
        .title(title)
        .color(serenity::Colour::new(color))
        .field(
            "Discord",
            if discord_ok { "Posted" } else { "Post failed" },
            true,
        )
        .field("Minecraft", result, true)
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
#[path = "../../tests/unit/commands/announce.rs"]
mod tests;
