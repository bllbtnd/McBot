//! Connects to Discord, registers slash commands, and handles bot-channel messages.

use crate::{
    Error, commands, config::Config, location_store::LocationStore, trigger_app::TriggerApp,
};
use poise::serenity_prelude as serenity;
use serenity::builder::{CreateEmbed, CreateEmbedFooter, CreateMessage, CreateThread, EditMessage};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const NON_BOT_MESSAGE_DELETE_DELAY: Duration = Duration::from_secs(60);
const ANNOUNCEMENT_DELETE_DELAY: Duration = Duration::from_hours(24);
const HOTLINE_THREAD_DELETE_DELAY: Duration = Duration::from_secs(24 * 60 * 60);
const HOTLINE_THREAD_GUIDE: &str = "**Hotline — how to report an incident**\n\
Please describe what is broken or down, when and where it happened, what you expected, and what actually happened. Include steps to reproduce it and any error messages you saw.\n\
You can attach screenshots or other images to your messages in this thread. Please do not share passwords, API keys, or other sensitive information.\n\
Keep updates and follow-up questions in this thread so the incident stays together. Human replies reset the inactivity timer. On the original post, only people with Discord's Administrator permission can use ✅ or 👀; other emoji reactions are ignored. React ✅ to resolve and delete the thread immediately. React 👀 to pause deletion; remove the last admin 👀 to restart the 24-hour timer. Otherwise, this thread and its original post are deleted after 24 hours without a human reply.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HotlineTimerEvent {
    Activity,
    Pause,
    Resume,
    Resolve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HotlineCleanupDecision {
    Delete,
    Keep,
}

struct HotlineThreadControl {
    starter_message_id: serenity::MessageId,
    events: tokio::sync::mpsc::UnboundedSender<HotlineTimerEvent>,
    eyes_reactors: HashSet<serenity::UserId>,
}

#[derive(Default)]
struct HotlineThreadRegistry {
    by_channel: HashMap<serenity::ChannelId, HotlineThreadControl>,
    by_starter: HashMap<serenity::MessageId, serenity::ChannelId>,
}

impl HotlineThreadRegistry {
    fn insert(
        &mut self,
        thread_id: serenity::ChannelId,
        starter_message_id: serenity::MessageId,
        events: tokio::sync::mpsc::UnboundedSender<HotlineTimerEvent>,
    ) {
        self.by_starter.insert(starter_message_id, thread_id);
        self.by_channel.insert(
            thread_id,
            HotlineThreadControl {
                starter_message_id,
                events,
                eyes_reactors: HashSet::new(),
            },
        );
    }

    fn event_sender_for_thread(
        &self,
        thread_id: serenity::ChannelId,
    ) -> Option<tokio::sync::mpsc::UnboundedSender<HotlineTimerEvent>> {
        self.by_channel
            .get(&thread_id)
            .map(|thread| thread.events.clone())
    }

    fn event_sender_for_starter(
        &self,
        starter_message_id: serenity::MessageId,
    ) -> Option<tokio::sync::mpsc::UnboundedSender<HotlineTimerEvent>> {
        let thread_id = self.by_starter.get(&starter_message_id)?;
        self.event_sender_for_thread(*thread_id)
    }

    fn add_eyes_reaction(
        &mut self,
        starter_message_id: serenity::MessageId,
        user_id: serenity::UserId,
    ) -> Option<tokio::sync::mpsc::UnboundedSender<HotlineTimerEvent>> {
        let thread_id = *self.by_starter.get(&starter_message_id)?;
        let thread = self.by_channel.get_mut(&thread_id)?;
        let was_unwatched = thread.eyes_reactors.is_empty();
        let is_new_reaction = thread.eyes_reactors.insert(user_id);
        (was_unwatched && is_new_reaction).then(|| thread.events.clone())
    }

    fn remove_eyes_reaction(
        &mut self,
        starter_message_id: serenity::MessageId,
        user_id: serenity::UserId,
    ) -> Option<tokio::sync::mpsc::UnboundedSender<HotlineTimerEvent>> {
        let thread_id = *self.by_starter.get(&starter_message_id)?;
        let thread = self.by_channel.get_mut(&thread_id)?;
        let was_reaction_removed = thread.eyes_reactors.remove(&user_id);
        (was_reaction_removed && thread.eyes_reactors.is_empty()).then(|| thread.events.clone())
    }

    fn remove_thread(&mut self, thread_id: serenity::ChannelId) {
        if let Some(thread) = self.by_channel.remove(&thread_id) {
            self.by_starter.remove(&thread.starter_message_id);
        }
    }
}

type HotlineThreads = Arc<tokio::sync::Mutex<HotlineThreadRegistry>>;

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
    hotline_channel_id: serenity::ChannelId,
    hotline_threads: HotlineThreads,
}

#[serenity::async_trait]
impl serenity::EventHandler for MessageCleanupHandler {
    async fn message(&self, ctx: serenity::Context, message: serenity::Message) {
        if message.channel_id != self.hotline_channel_id
            && let Some(delete_after) = message_cleanup_delay(
                message.channel_id,
                self.bot_channel_id,
                self.announcements_channel_id,
                message.author.bot,
            )
        {
            // Wait without blocking Discord's event handler from processing new messages.
            let message_to_delete = message.clone();
            let context = ctx.clone();
            tokio::spawn(async move {
                tokio::time::sleep(delete_after).await;
                if let Err(error) = message_to_delete.delete(&context.http).await {
                    eprintln!(
                        "Failed to delete message {} after a {:?} cleanup delay: {error}",
                        message_to_delete.id, delete_after
                    );
                }
            });
        }

        if message.author.bot {
            return;
        }

        if message.channel_id == self.hotline_channel_id {
            self.open_hotline_thread(ctx, message).await;
            return;
        }

        let activity = self
            .hotline_threads
            .lock()
            .await
            .event_sender_for_thread(message.channel_id);
        if let Some(activity) = activity {
            send_hotline_timer_event(message.channel_id, activity, HotlineTimerEvent::Activity);
        }
    }

    async fn reaction_add(&self, ctx: serenity::Context, reaction: serenity::Reaction) {
        if !is_admin_reaction(&ctx, &reaction) {
            return;
        }

        let timer_event = if reaction_is(&reaction, "✅") {
            self.hotline_threads
                .lock()
                .await
                .event_sender_for_starter(reaction.message_id)
                .map(|sender| (sender, HotlineTimerEvent::Resolve))
        } else if reaction_is(&reaction, "👀") {
            let Some(user_id) = reaction.user_id else {
                return;
            };
            self.hotline_threads
                .lock()
                .await
                .add_eyes_reaction(reaction.message_id, user_id)
                .map(|sender| (sender, HotlineTimerEvent::Pause))
        } else {
            None
        };

        if let Some((sender, event)) = timer_event {
            send_hotline_timer_event(reaction.channel_id, sender, event);
        }
    }

    async fn reaction_remove(&self, _ctx: serenity::Context, reaction: serenity::Reaction) {
        if !reaction_is(&reaction, "👀") {
            return;
        }
        let Some(user_id) = reaction.user_id else {
            return;
        };

        let timer_event = self
            .hotline_threads
            .lock()
            .await
            .remove_eyes_reaction(reaction.message_id, user_id);
        if let Some(sender) = timer_event {
            send_hotline_timer_event(reaction.channel_id, sender, HotlineTimerEvent::Resume);
        }
    }
}

fn is_admin_reaction(ctx: &serenity::Context, reaction: &serenity::Reaction) -> bool {
    let Some(guild_id) = reaction.guild_id else {
        return false;
    };
    let Some(member) = reaction.member.as_ref() else {
        return false;
    };

    ctx.cache
        .guild(guild_id)
        .is_some_and(|guild| has_admin_permission(guild.member_permissions(member)))
}

fn has_admin_permission(permissions: serenity::Permissions) -> bool {
    permissions.contains(serenity::Permissions::ADMINISTRATOR)
}

fn reaction_is(reaction: &serenity::Reaction, expected_emoji: &str) -> bool {
    matches!(
        &reaction.emoji,
        serenity::ReactionType::Unicode(emoji) if emoji == expected_emoji
    )
}

fn send_hotline_timer_event(
    thread_id: serenity::ChannelId,
    sender: tokio::sync::mpsc::UnboundedSender<HotlineTimerEvent>,
    event: HotlineTimerEvent,
) {
    if let Err(error) = sender.send(event) {
        eprintln!("Failed to update hotline timer for thread {thread_id}: {error}");
    }
}

impl MessageCleanupHandler {
    async fn open_hotline_thread(&self, ctx: serenity::Context, message: serenity::Message) {
        let thread_name = format!("Hotline - {}", message.author.name);
        let thread = match message
            .channel_id
            .create_thread_from_message(
                &ctx.http,
                message.id,
                CreateThread::new(thread_name)
                    .auto_archive_duration(serenity::model::channel::AutoArchiveDuration::OneDay),
            )
            .await
        {
            Ok(thread) => thread,
            Err(error) => {
                eprintln!(
                    "Failed to open a hotline thread for message {}: {error}",
                    message.id
                );
                return;
            }
        };

        let (event_sender, event_receiver) = tokio::sync::mpsc::unbounded_channel();
        self.hotline_threads
            .lock()
            .await
            .insert(thread.id, message.id, event_sender);

        let active_threads = Arc::clone(&self.hotline_threads);
        let context_for_cleanup = ctx.clone();
        let starter_message_for_cleanup = message.clone();
        let thread_id = thread.id;
        tokio::spawn(async move {
            delete_hotline_thread_after_inactivity(
                context_for_cleanup,
                thread_id,
                starter_message_for_cleanup,
                event_receiver,
                active_threads,
            )
            .await;
        });

        if let Err(error) = thread
            .id
            .send_message(
                &ctx.http,
                CreateMessage::new().content(HOTLINE_THREAD_GUIDE),
            )
            .await
        {
            eprintln!(
                "Failed to send hotline instructions in thread {}: {error}",
                thread.id
            );
        }
    }
}

async fn delete_hotline_thread_after_inactivity(
    ctx: serenity::Context,
    thread_id: serenity::ChannelId,
    starter_message: serenity::Message,
    mut events: tokio::sync::mpsc::UnboundedReceiver<HotlineTimerEvent>,
    active_threads: HotlineThreads,
) {
    if wait_for_hotline_cleanup(&mut events, HOTLINE_THREAD_DELETE_DELAY).await
        == HotlineCleanupDecision::Keep
    {
        return;
    }

    active_threads.lock().await.remove_thread(thread_id);

    if let Err(error) = thread_id.delete(&ctx.http).await {
        eprintln!("Failed to delete hotline thread {thread_id}: {error}");
    }
    if let Err(error) = starter_message.delete(&ctx.http).await {
        eprintln!(
            "Failed to delete hotline starter message {}: {error}",
            starter_message.id
        );
    }
}

async fn wait_for_hotline_cleanup(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<HotlineTimerEvent>,
    delay: Duration,
) -> HotlineCleanupDecision {
    let mut paused = false;
    let mut deadline = tokio::time::Instant::now() + delay;

    loop {
        if paused {
            match events.recv().await {
                Some(HotlineTimerEvent::Resolve) => return HotlineCleanupDecision::Delete,
                Some(HotlineTimerEvent::Resume) => {
                    paused = false;
                    deadline = tokio::time::Instant::now() + delay;
                }
                Some(HotlineTimerEvent::Activity | HotlineTimerEvent::Pause) => {}
                None => return HotlineCleanupDecision::Keep,
            }
            continue;
        }

        tokio::select! {
            _ = tokio::time::sleep_until(deadline) => return HotlineCleanupDecision::Delete,
            event = events.recv() => match event {
                Some(HotlineTimerEvent::Activity | HotlineTimerEvent::Resume) => {
                    deadline = tokio::time::Instant::now() + delay;
                }
                Some(HotlineTimerEvent::Pause) => paused = true,
                Some(HotlineTimerEvent::Resolve) => return HotlineCleanupDecision::Delete,
                None => return HotlineCleanupDecision::Keep,
            }
        }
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
    let hotline_channel_id = serenity::ChannelId::new(config.hotline_channel_id);
    let hotline_threads = Arc::new(tokio::sync::Mutex::new(HotlineThreadRegistry::default()));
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
        hotline_channel_id,
        hotline_threads,
    })
    .framework(framework)
    .await?;

    client.start().await?;
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/bot.rs"]
mod tests;
