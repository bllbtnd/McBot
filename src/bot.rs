//! Connects to Discord, registers slash commands, and handles bot-channel messages.

use crate::{
    Error, commands, config::Config, location_store::LocationStore, trigger_app::TriggerApp,
};
use poise::serenity_prelude as serenity;
use serenity::builder::{CreateEmbed, CreateEmbedFooter, CreateMessage, EditMessage};
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const NON_BOT_MESSAGE_DELETE_DELAY: Duration = Duration::from_secs(60);
const ANNOUNCEMENT_DELETE_DELAY: Duration = Duration::from_hours(24);

pub struct BotData {
    pub trigger_app: TriggerApp,
    pub start_lock: tokio::sync::Mutex<()>,
    pub bot_channel_id: serenity::ChannelId,
    pub announcements_channel_id: serenity::ChannelId,
    pub locations: LocationStore,
    pub command_guide: tokio::sync::RwLock<Option<CreateEmbed>>,
}

pub type Context<'a> = poise::Context<'a, Arc<BotData>, Error>;

pub async fn check_bot_channel(ctx: &Context<'_>) -> Result<bool, Error> {
    ctx.defer_ephemeral().await?;

    let bot_channel_id = ctx.data().bot_channel_id;
    if ctx.channel_id() != bot_channel_id {
        ctx.say(format!("Please use <#{bot_channel_id}> for bot commands."))
            .await?;
        return Ok(false);
    }

    Ok(true)
}

fn message_cleanup_delay(
    message_channel_id: serenity::ChannelId,
    bot_channel_id: serenity::ChannelId,
    announcement_channel_id: serenity::ChannelId,
    author_is_bot: bool,
) -> Option<Duration> {
    if message_channel_id == bot_channel_id && !author_is_bot {
        Some(NON_BOT_MESSAGE_DELETE_DELAY)
    } else if message_channel_id == announcement_channel_id {
        Some(ANNOUNCEMENT_DELETE_DELAY)
    } else {
        None
    }
}

struct MessageCleanupHandler {
    bot_channel_id: serenity::ChannelId,
    announcements_channel_id: serenity::ChannelId,
}

#[serenity::async_trait]
impl serenity::EventHandler for MessageCleanupHandler {
    async fn message(&self, ctx: serenity::Context, message: serenity::Message) {
        let Some(delete_after) = message_cleanup_delay(
            message.channel_id,
            self.bot_channel_id,
            self.announcements_channel_id,
            message.author.bot,
        ) else {
            return;
        };

        // Wait without blocking Discord's event handler from processing new messages.
        tokio::spawn(async move {
            tokio::time::sleep(delete_after).await;
            if let Err(error) = message.delete(&ctx).await {
                eprintln!(
                    "Failed to delete message {} after a {:?} cleanup delay: {error}",
                    message.id, delete_after
                );
            }
        });
    }
}

fn build_command_guide(
    commands: &[poise::Command<Arc<BotData>, Error>],
    bot_channel_id: serenity::ChannelId,
    bot_name: &str,
    bot_user_id: serenity::UserId,
    avatar_url: &str,
    started_at: u64,
    command_scope: &str,
) -> CreateEmbed {
    let slash_command_count = commands
        .iter()
        .filter(|command| command.slash_action.is_some())
        .count();
    let mut embed = CreateEmbed::new()
        .title("⛏️ Minecraft Server Bot | Command Guide")
        .description(format!(
            "Run these slash commands in <#{bot_channel_id}>. Replies are private and visible only to you.\n\n\
             🟢 **Online** · Restarted <t:{started_at}:F> (<t:{started_at}:R>)."
        ))
        .color(serenity::Colour::from_rgb(69, 130, 91))
        .thumbnail(avatar_url)
        .field(
            "Bot",
            format!("**{bot_name}** · <@{bot_user_id}>\nID: `{bot_user_id}`"),
            true,
        )
        .field(
            "Runtime",
            format!(
                "Version: `v{}`\nCommand scope: **{command_scope}**\nSlash commands: **{slash_command_count}**",
                env!("CARGO_PKG_VERSION")
            ),
            true,
        )
        .footer(CreateEmbedFooter::new(
            "This guide refreshes automatically when the bot starts.",
        ));

    for command in commands
        .iter()
        .filter(|command| command.slash_action.is_some())
    {
        let description = command
            .description
            .as_deref()
            .or_else(|| {
                command
                    .description_localizations
                    .get("en-US")
                    .map(String::as_str)
            })
            .unwrap_or("No description provided.");
        let arguments = command
            .parameters
            .iter()
            .map(|parameter| {
                if parameter.required {
                    format!("<{}>", parameter.name)
                } else {
                    format!("[{}]", parameter.name)
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let usage = if arguments.is_empty() {
            format!("`/{}`", command.name)
        } else {
            format!("`/{} {arguments}`", command.name)
        };
        let parameter_help = command
            .parameters
            .iter()
            .filter_map(|parameter| {
                parameter
                    .description
                    .as_deref()
                    .map(|description| format!("**{}:** {description}", parameter.name))
            })
            .collect::<Vec<_>>()
            .join("\n");
        let details = if parameter_help.is_empty() {
            format!("{description}\n{usage}")
        } else {
            format!("{description}\n{usage}\n{parameter_help}")
        };

        embed = embed.field(format!("/{}", command.name), details, false);
    }

    embed
}

async fn publish_or_update_command_guide(
    ctx: &serenity::Context,
    bot_channel_id: serenity::ChannelId,
    message_id: Option<u64>,
    bot_user_id: serenity::UserId,
    guide: CreateEmbed,
) -> Result<(serenity::MessageId, bool), Error> {
    match message_id {
        Some(message_id) => {
            let mut message = bot_channel_id
                .message(ctx, serenity::MessageId::new(message_id))
                .await?;
            if message.author.id != bot_user_id {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "BOT_INFO_MESSAGE_ID must identify a message authored by this bot",
                )
                .into());
            }

            message
                .edit(ctx, EditMessage::new().content("").embed(guide))
                .await?;
            Ok((message.id, false))
        }
        None => {
            let message = bot_channel_id
                .send_message(ctx, CreateMessage::new().embed(guide))
                .await?;
            Ok((message.id, true))
        }
    }
}

pub async fn run(config: Config) -> Result<(), Error> {
    let locations = LocationStore::load("data/locations.json").await?;
    let bot_channel_id = serenity::ChannelId::new(config.bot_channel_id);
    let announcements_channel_id = serenity::ChannelId::new(config.announcements_channel_id);
    let bot_info_message_id = config.bot_info_message_id;
    let bot_data = Arc::new(BotData {
        trigger_app: TriggerApp::new(config.trigger_app_url, config.trigger_api_key),
        start_lock: tokio::sync::Mutex::new(()),
        bot_channel_id,
        announcements_channel_id,
        locations,
        command_guide: tokio::sync::RwLock::new(None),
    });

    let guild_id_override = config.guild_id;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![
                commands::help(),
                commands::status(),
                commands::leaderboard(),
                commands::announce(),
                commands::start(),
                commands::locations(),
                commands::add_location(),
            ],
            ..Default::default()
        })
        .setup(move |ctx, ready, framework| {
            let bot_data = Arc::clone(&bot_data);
            let guild_id = guild_id_override;
            let bot_name = ready.user.name.clone();
            let bot_user_id = ready.user.id;
            let avatar_url = ready.user.face();

            Box::pin(async move {
                let registered_commands = &framework.options().commands;
                // Register commands only in the configured server while GUILD_ID is set.
                let registration = match guild_id {
                    Some(guild_id) => {
                        if let Err(error) =
                            serenity::Command::set_global_commands(&ctx.http, vec![]).await
                        {
                            eprintln!("Failed to clear global commands: {error}");
                        }

                        poise::builtins::register_in_guild(
                            ctx,
                            registered_commands,
                            serenity::GuildId::new(guild_id),
                        )
                        .await
                    }
                    None => poise::builtins::register_globally(ctx, registered_commands).await,
                };

                registration?;
                let started_at = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
                let command_scope = if guild_id.is_some() {
                    "This server"
                } else {
                    "Global"
                };
                let guide = build_command_guide(
                    registered_commands,
                    bot_data.bot_channel_id,
                    &bot_name,
                    bot_user_id,
                    &avatar_url,
                    started_at,
                    command_scope,
                );
                let (guide_message_id, created) = publish_or_update_command_guide(
                    ctx,
                    bot_data.bot_channel_id,
                    bot_info_message_id,
                    bot_user_id,
                    guide.clone(),
                )
                .await?;
                *bot_data.command_guide.write().await = Some(guide);
                if created {
                    println!(
                        "Connected as {bot_name}; registered {} commands and created the command guide. Pin message {} and set BOT_INFO_MESSAGE_ID to this ID for future updates.",
                        registered_commands.len(),
                        guide_message_id
                    );
                } else {
                    println!(
                        "Connected as {bot_name}; registered {} commands and updated the command guide",
                        registered_commands.len()
                    );
                }

                Ok(bot_data)
            })
        })
        .build();

    let mut client = serenity::ClientBuilder::new(
        config.discord_token,
        serenity::GatewayIntents::non_privileged(),
    )
    .event_handler(MessageCleanupHandler {
        bot_channel_id,
        announcements_channel_id,
    })
    .framework(framework)
    .await?;

    client.start().await?;
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/bot.rs"]
mod tests;
