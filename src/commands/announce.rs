//! Previews announcements before sending them to Discord and Minecraft.

use crate::{
    Error,
    bot::{Context, check_bot_channel},
    services::announcement::{
        AnnouncementColor as AnnouncementColorValue, AnnouncementInputError, MessageInputError,
        MinecraftDelivery, prepare_announcement, prepare_message, send_to_minecraft,
    },
};
use poise::serenity_prelude::{
    self as serenity, ButtonStyle, ComponentInteractionCollector, CreateActionRow, CreateButton,
    CreateEmbedFooter, CreateInteractionResponse, CreateInteractionResponseMessage,
    ModalInteractionCollector,
    builder::{CreateEmbed, CreateEmbedAuthor, CreateMessage},
};
use poise::{CreateReply, Modal};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, poise::ChoiceParameter)]
enum AnnouncementColorChoice {
    Gold,
    Aqua,
    Green,
    Red,
    Yellow,
    White,
    Gray,
}

impl From<AnnouncementColorChoice> for AnnouncementColorValue {
    fn from(color: AnnouncementColorChoice) -> Self {
        match color {
            AnnouncementColorChoice::Gold => Self::Gold,
            AnnouncementColorChoice::Aqua => Self::Aqua,
            AnnouncementColorChoice::Green => Self::Green,
            AnnouncementColorChoice::Red => Self::Red,
            AnnouncementColorChoice::Yellow => Self::Yellow,
            AnnouncementColorChoice::White => Self::White,
            AnnouncementColorChoice::Gray => Self::Gray,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PreviewDecision {
    Send,
    Cancel,
}

impl AnnouncementColorChoice {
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
    description_localized(
        "en-US",
        "Send to Discord and Minecraft; the Discord post is deleted after 24 hours"
    )
)]
pub async fn announce(
    ctx: Context<'_>,
    #[description = "Message to broadcast (up to 256 characters)"] message: String,
    #[description = "Optional: gold, aqua, green, red, yellow, white, or gray"] color: Option<
        AnnouncementColorChoice,
    >,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let announcement = match prepare_announcement(&ctx.author().name, &message) {
        Ok(announcement) => announcement,
        Err(AnnouncementInputError::InvalidUsername) => {
            ctx.say("Your Discord username could not be used for the announcement.")
                .await?;
            return Ok(());
        }
        Err(AnnouncementInputError::InvalidMessageLength) => {
            ctx.say("The announcement must be between 1 and 256 characters after cleanup.")
                .await?;
            return Ok(());
        }
    };
    let username = announcement.username;
    let mut draft_message = announcement.message;

    let channel = ctx.data().announcements_channel_id;
    let make_preview = |text: &str| preview(&username, text, color, channel);
    let reply = ctx.send(make_preview(&draft_message)).await?;
    let preview_message_id = reply.message().await?.id;
    let preview_expires_at = Instant::now() + Duration::from_secs(180);
    let discord = ctx.serenity_context();
    let mut open_modal_id: Option<String> = None;

    // Closing a modal emits no event. Keep listening for the original buttons too.
    let decision = loop {
        let button_interactions = ComponentInteractionCollector::new(&discord.shard)
            .author_id(ctx.author().id)
            .message_id(preview_message_id);
        let modal_submissions = ModalInteractionCollector::new(&discord.shard)
            .author_id(ctx.author().id)
            .custom_ids(open_modal_id.clone().into_iter().collect());
        tokio::select! {
            // Expiration sends the latest valid draft automatically.
            _ = tokio::time::sleep_until(preview_expires_at.into()) => break PreviewDecision::Send,
            Some(button_interaction) = button_interactions.next() => {
                if button_interaction.data.custom_id == "announce_edit" {
                    let modal_id = button_interaction.id.to_string();
                    let form = EditAnnouncement { message: draft_message.clone() };
                    button_interaction.create_response(discord, EditAnnouncement::create(Some(form), modal_id.clone())).await?;
                    open_modal_id = Some(modal_id);
                    continue;
                }
                button_interaction.create_response(discord, CreateInteractionResponse::Acknowledge).await?;
                if button_interaction.data.custom_id == "announce_send" {
                    break PreviewDecision::Send;
                }
                break PreviewDecision::Cancel;
            }
            Some(modal_submission) = modal_submissions.next(), if open_modal_id.is_some() => {
                open_modal_id = None;
                let edited_message = EditAnnouncement::parse(modal_submission.data.clone())?.message;
                let edited = match prepare_message(&edited_message) {
                    Ok(message) => message,
                    Err(MessageInputError::InvalidLength) => {
                    // Keep the previous draft and preview open; only reject this edit.
                    let warning = CreateInteractionResponseMessage::new()
                        .ephemeral(true)
                        .content("Edit ignored · The message must be 1–256 characters after cleanup. Your previous draft is unchanged.");
                    modal_submission.create_response(discord, CreateInteractionResponse::Message(warning)).await?;
                    continue;
                    }
                };
                modal_submission.create_response(discord, CreateInteractionResponse::Acknowledge).await?;
                draft_message = edited;
                reply.edit(ctx, make_preview(&draft_message)).await?;
            }
        }
    };
    if decision == PreviewDecision::Cancel {
        let notice = CreateEmbed::new()
            .title("Announcement cancelled")
            .description("Nothing was sent.");
        reply.edit(ctx, closed_reply(notice)).await?;
        return Ok(());
    }
    let progress = CreateEmbed::new().title("Sending announcement…");
    reply.edit(ctx, closed_reply(progress)).await?;

    let embed = announcement_embed(&username, &draft_message, color);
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

    // Members without a saved `/connect` link keep their Discord name in Minecraft.
    let minecraft_username = ctx
        .data()
        .connections
        .minecraft_username(ctx.author().id.get())
        .await
        .unwrap_or_else(|| username.clone());
    let minecraft_result = send_to_minecraft(
        &ctx.data().trigger_app,
        &minecraft_username,
        &draft_message,
        color.map(AnnouncementColorValue::from),
    )
    .await;

    let receipt = delivery_receipt(discord_error.is_none(), minecraft_result);
    reply.edit(ctx, closed_reply(receipt)).await?;

    Ok(())
}

fn announcement_embed(
    username: &str,
    message: &str,
    color: Option<AnnouncementColorChoice>,
) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .author(CreateEmbedAuthor::new(username))
        .description(message)
        .footer(CreateEmbedFooter::new(
            "This announcement is automatically deleted from Discord after 24 hours.",
        ));
    if let Some(color) = color {
        embed = embed.color(color.discord_color());
    }
    embed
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
    color: Option<AnnouncementColorChoice>,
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
            "Discord post deleted after 24 hours · Sends automatically after 3 minutes · Discord still receives the post if Minecraft is offline",
        ));
    CreateReply::default()
        .ephemeral(true)
        .embed(embed)
        .components(vec![CreateActionRow::Buttons(vec![
            CreateButton::new("announce_send")
                .label("Send")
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

#[cfg(test)]
#[path = "../../tests/unit/commands/announce.rs"]
mod tests;
