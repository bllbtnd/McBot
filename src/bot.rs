//! Connects to Discord, registers slash commands, and handles bot-channel messages.

use crate::{
    Error, commands,
    config::Config,
    connection_store::ConnectionStore,
    hotline_store::{HotlineReservation, HotlineStore, HotlineThreadRecord},
    location_store::LocationStore,
    player_stats::PlayerStatsStore,
    stats_server,
    trigger_app::TriggerApp,
};
use poise::serenity_prelude as serenity;
use serenity::builder::{CreateEmbed, CreateEmbedFooter, CreateMessage, CreateThread, EditMessage};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const MEMBER_ROLE_ID: u64 = 1_587_014_608_831_381_696;
pub const CONNECT_REQUIREMENT_NOTICE: &str = "⚠️ `/connect` can whitelist you only while Minecraft is running; use `/start` first if it is offline. `/start` is available without the member role.";

const NON_BOT_MESSAGE_DELETE_DELAY: Duration = Duration::from_secs(60);
const ANNOUNCEMENT_DELETE_DELAY: Duration = Duration::from_hours(24);
const HOTLINE_THREAD_DELETE_DELAY: Duration = Duration::from_secs(24 * 60 * 60);
const HOTLINE_RESOLVED_DELETE_DELAY: Duration = Duration::from_secs(60 * 60);
const HOTLINE_THREAD_GUIDE: &str = "**Hotline — how to report an incident**\n\
Please describe what is broken or down, when and where it happened, what you expected, and what actually happened. Include steps to reproduce it and any error messages you saw.\n\
You can attach screenshots or other images to your messages in this thread. Please do not share passwords, API keys, or other sensitive information.\n\
Keep updates and follow-up questions in this thread so the incident stays together. Human replies reset the inactivity timer. On the original post, only people with Discord's Administrator permission can use ✅ or 👀; other emoji reactions are ignored. React ✅ to resolve the report. The report owner gets a DM, and the thread and its original post are deleted after 1 hour. Manually deleting either the thread or its original post also deletes the other. React 👀 to pause deletion; remove the last admin 👀 to restart the 24-hour timer. Otherwise, this thread and its original post are deleted after 24 hours without a human reply. Each person can have only one open hotline thread at a time.";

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

#[derive(Clone, Copy)]
enum HotlineDeletedPart {
    Thread,
    StarterMessage,
}

struct HotlineThreadControl {
    starter_message_id: serenity::MessageId,
    events: tokio::sync::mpsc::UnboundedSender<HotlineTimerEvent>,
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

    fn thread_for_starter(
        &self,
        starter_message_id: serenity::MessageId,
    ) -> Option<(
        serenity::ChannelId,
        tokio::sync::mpsc::UnboundedSender<HotlineTimerEvent>,
    )> {
        let thread_id = self.by_starter.get(&starter_message_id)?;
        Some((*thread_id, self.by_channel.get(thread_id)?.events.clone()))
    }

    fn starter_for_thread(&self, thread_id: serenity::ChannelId) -> Option<serenity::MessageId> {
        self.by_channel
            .get(&thread_id)
            .map(|thread| thread.starter_message_id)
    }

    fn remove_thread(&mut self, thread_id: serenity::ChannelId) {
        if let Some(thread) = self.by_channel.remove(&thread_id) {
            self.by_starter.remove(&thread.starter_message_id);
        }
    }
}

type HotlineThreads = Arc<tokio::sync::Mutex<HotlineThreadRegistry>>;

struct HotlineTimerTask {
    record: HotlineThreadRecord,
    events: tokio::sync::mpsc::UnboundedReceiver<HotlineTimerEvent>,
}

pub struct BotData {
    pub trigger_app: TriggerApp,
    pub start_lock: tokio::sync::Mutex<()>,
    pub connection_lock: tokio::sync::Mutex<()>,
    pub bot_channel_id: serenity::ChannelId,
    pub announcements_channel_id: serenity::ChannelId,
    pub locations: LocationStore,
    pub connections: ConnectionStore,
    pub player_stats: Arc<PlayerStatsStore>,
    pub command_guide: tokio::sync::RwLock<Option<CreateEmbed>>,
}

pub type Context<'a> = poise::Context<'a, Arc<BotData>, Error>;

pub async fn check_bot_channel_only(ctx: &Context<'_>) -> Result<bool, Error> {
    ctx.defer_ephemeral().await?;

    let bot_channel_id = ctx.data().bot_channel_id;
    if ctx.channel_id() != bot_channel_id {
        ctx.say(format!("Please use <#{bot_channel_id}> for bot commands."))
            .await?;
        return Ok(false);
    }

    Ok(true)
}

pub async fn check_bot_channel(ctx: &Context<'_>) -> Result<bool, Error> {
    if !check_bot_channel_only(ctx).await? {
        return Ok(false);
    }

    let Some(member) = ctx.author_member().await else {
        ctx.say("This command is only available in the Discord server.")
            .await?;
        return Ok(false);
    };
    if !member
        .roles
        .contains(&serenity::RoleId::new(MEMBER_ROLE_ID))
    {
        ctx.say("You need the member role to use this command. Run `/connect` first.")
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
    hotline_store: Arc<HotlineStore>,
    recovered_hotline_threads: Arc<tokio::sync::Mutex<Vec<HotlineTimerTask>>>,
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
            match self
                .hotline_store
                .reset_timer(message.channel_id.get())
                .await
            {
                Ok(true) => send_hotline_timer_event(
                    message.channel_id,
                    activity,
                    HotlineTimerEvent::Activity,
                ),
                Ok(false) => {}
                Err(error) => eprintln!(
                    "Failed to persist activity for hotline thread {}: {error}",
                    message.channel_id
                ),
            }
        }
    }

    async fn message_delete(
        &self,
        ctx: serenity::Context,
        channel_id: serenity::ChannelId,
        deleted_message_id: serenity::MessageId,
        _guild_id: Option<serenity::GuildId>,
    ) {
        if channel_id != self.hotline_channel_id {
            return;
        }

        let target = self
            .hotline_threads
            .lock()
            .await
            .thread_for_starter(deleted_message_id)
            .map(|(thread_id, _)| thread_id);
        if let Some(thread_id) = target {
            self.delete_hotline_counterpart(
                &ctx,
                thread_id,
                deleted_message_id,
                HotlineDeletedPart::StarterMessage,
            )
            .await;
        }
    }

    async fn message_delete_bulk(
        &self,
        ctx: serenity::Context,
        channel_id: serenity::ChannelId,
        deleted_message_ids: Vec<serenity::MessageId>,
        _guild_id: Option<serenity::GuildId>,
    ) {
        if channel_id != self.hotline_channel_id {
            return;
        }

        for starter_message_id in deleted_message_ids {
            let target = self
                .hotline_threads
                .lock()
                .await
                .thread_for_starter(starter_message_id)
                .map(|(thread_id, _)| thread_id);
            if let Some(thread_id) = target {
                self.delete_hotline_counterpart(
                    &ctx,
                    thread_id,
                    starter_message_id,
                    HotlineDeletedPart::StarterMessage,
                )
                .await;
            }
        }
    }

    async fn thread_delete(
        &self,
        ctx: serenity::Context,
        thread: serenity::model::channel::PartialGuildChannel,
        _full_thread_data: Option<serenity::model::channel::GuildChannel>,
    ) {
        let thread_id = thread.id;
        let starter_message_id = self
            .hotline_threads
            .lock()
            .await
            .starter_for_thread(thread_id);
        if let Some(starter_message_id) = starter_message_id {
            self.delete_hotline_counterpart(
                &ctx,
                thread_id,
                starter_message_id,
                HotlineDeletedPart::Thread,
            )
            .await;
        }
    }

    async fn reaction_add(&self, ctx: serenity::Context, reaction: serenity::Reaction) {
        if !is_admin_reaction(&ctx, &reaction) {
            return;
        }

        let target = self
            .hotline_threads
            .lock()
            .await
            .thread_for_starter(reaction.message_id);
        let Some((thread_id, sender)) = target else {
            return;
        };

        if reaction_is(&reaction, "✅") {
            match self
                .hotline_store
                .mark_resolved(thread_id.get(), HOTLINE_RESOLVED_DELETE_DELAY, true)
                .await
            {
                Ok(Some(record)) => {
                    send_hotline_timer_event(thread_id, sender, HotlineTimerEvent::Resolve);
                    notify_resolved_owner(&ctx, &self.hotline_store, &record).await;
                }
                Ok(None) => {}
                Err(error) => eprintln!(
                    "Failed to persist resolution for hotline thread {thread_id}: {error}"
                ),
            }
        } else if reaction_is(&reaction, "👀") {
            let Some(user_id) = reaction.user_id else {
                return;
            };
            match self
                .hotline_store
                .add_eyes_reactor(thread_id.get(), user_id.get())
                .await
            {
                Ok(true) => send_hotline_timer_event(thread_id, sender, HotlineTimerEvent::Pause),
                Ok(false) => {}
                Err(error) => eprintln!(
                    "Failed to persist eyes reaction for hotline thread {thread_id}: {error}"
                ),
            }
        }
    }

    async fn reaction_remove(&self, _ctx: serenity::Context, reaction: serenity::Reaction) {
        if !reaction_is(&reaction, "👀") {
            return;
        }
        let Some(user_id) = reaction.user_id else {
            return;
        };

        let target = self
            .hotline_threads
            .lock()
            .await
            .thread_for_starter(reaction.message_id);
        let Some((thread_id, sender)) = target else {
            return;
        };

        match self
            .hotline_store
            .remove_eyes_reactor(thread_id.get(), user_id.get())
            .await
        {
            Ok(true) => send_hotline_timer_event(thread_id, sender, HotlineTimerEvent::Resume),
            Ok(false) => {}
            Err(error) => {
                eprintln!("Failed to persist eyes removal for hotline thread {thread_id}: {error}")
            }
        }
    }

    async fn ready(&self, ctx: serenity::Context, _ready: serenity::Ready) {
        let tasks = std::mem::take(&mut *self.recovered_hotline_threads.lock().await);
        for task in tasks {
            spawn_hotline_timer(
                ctx.clone(),
                self.hotline_channel_id,
                task.record,
                task.events,
                Arc::clone(&self.hotline_store),
                Arc::clone(&self.hotline_threads),
            );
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

pub(crate) fn has_admin_permission(permissions: serenity::Permissions) -> bool {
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

async fn notify_resolved_owner(
    ctx: &serenity::Context,
    store: &HotlineStore,
    record: &HotlineThreadRecord,
) {
    if !record.notify_owner || record.owner_notified {
        return;
    }

    let owner = match serenity::UserId::new(record.owner_id)
        .to_user(&ctx.http)
        .await
    {
        Ok(owner) => owner,
        Err(error) => {
            eprintln!(
                "Failed to find owner {} of resolved hotline thread {}: {error}",
                record.owner_id, record.thread_id
            );
            return;
        }
    };

    let thread_id = serenity::ChannelId::new(record.thread_id);
    if let Err(error) = owner
        .dm(
            &ctx.http,
            CreateMessage::new().content(format!(
                "An admin marked your hotline report as resolved. It will be deleted in 1 hour: <#{thread_id}>."
            )),
        )
        .await
    {
        eprintln!(
            "Failed to notify owner {} of resolved hotline thread {}: {error}",
            record.owner_id, record.thread_id
        );
        return;
    }

    if let Err(error) = store.mark_owner_notified(record.thread_id).await {
        eprintln!(
            "Failed to persist notification for resolved hotline thread {}: {error}",
            record.thread_id
        );
    }
}

impl MessageCleanupHandler {
    async fn delete_hotline_counterpart(
        &self,
        ctx: &serenity::Context,
        thread_id: serenity::ChannelId,
        starter_message_id: serenity::MessageId,
        deleted_part: HotlineDeletedPart,
    ) {
        let delete_result = match deleted_part {
            HotlineDeletedPart::Thread => {
                self.hotline_channel_id
                    .delete_message(&ctx.http, starter_message_id)
                    .await
            }
            HotlineDeletedPart::StarterMessage => thread_id.delete(&ctx.http).await.map(|_| ()),
        };

        if let Err(error) = delete_result
            && !is_not_found(&error)
        {
            eprintln!(
                "Failed to delete the remaining hotline item for thread {thread_id}: {error}"
            );
            return;
        }

        if let Err(error) = self.hotline_store.remove(thread_id.get()).await {
            eprintln!(
                "Failed to remove deleted hotline thread {thread_id} from persistence: {error}"
            );
            return;
        }
        self.hotline_threads.lock().await.remove_thread(thread_id);
    }

    async fn open_hotline_thread(&self, ctx: serenity::Context, message: serenity::Message) {
        let owner_id = message.author.id.get();
        match self.hotline_store.reserve_owner(owner_id).await {
            HotlineReservation::AlreadyOpen(thread_id) => {
                self.remove_duplicate_hotline_post(
                    &ctx,
                    &message,
                    format!(
                        "You already have an open hotline thread: <#{thread_id}>. I removed this second post; please continue in your existing thread."
                    ),
                )
                .await;
                return;
            }
            HotlineReservation::AlreadyOpening => {
                self.remove_duplicate_hotline_post(
                    &ctx,
                    &message,
                    "Your first hotline thread is still being created. I removed this extra post; please continue in the thread once it appears.".to_owned(),
                )
                .await;
                return;
            }
            HotlineReservation::Reserved => {}
        }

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
                self.hotline_store.release_owner(owner_id).await;
                eprintln!(
                    "Failed to open a hotline thread for message {}: {error}",
                    message.id
                );
                if let Err(dm_error) = message
                    .author
                    .dm(
                        &ctx.http,
                        CreateMessage::new().content(
                            "I couldn't open a hotline thread for your post. It has been left in the channel; please try again later.",
                        ),
                    )
                    .await
                {
                    eprintln!(
                        "Failed to notify user {} about hotline thread creation failure: {dm_error}",
                        message.author.id
                    );
                }
                return;
            }
        };

        let (event_sender, event_receiver) = tokio::sync::mpsc::unbounded_channel();
        let thread_id = thread.id;
        self.hotline_threads
            .lock()
            .await
            .insert(thread_id, message.id, event_sender);

        let record = match HotlineThreadRecord::new(thread_id.get(), message.id.get(), owner_id) {
            Ok(record) => record,
            Err(error) => {
                self.hotline_threads.lock().await.remove_thread(thread_id);
                self.hotline_store.release_owner(owner_id).await;
                self.delete_untracked_hotline_post(&ctx, thread_id, &message)
                    .await;
                eprintln!("Failed to create a hotline timer for thread {thread_id}: {error}");
                return;
            }
        };
        if let Err(error) = self.hotline_store.insert(record.clone()).await {
            self.hotline_threads.lock().await.remove_thread(thread_id);
            self.hotline_store.release_owner(owner_id).await;
            self.delete_untracked_hotline_post(&ctx, thread_id, &message)
                .await;
            eprintln!("Failed to persist hotline thread {thread_id}: {error}");
            return;
        }

        spawn_hotline_timer(
            ctx.clone(),
            self.hotline_channel_id,
            record,
            event_receiver,
            Arc::clone(&self.hotline_store),
            Arc::clone(&self.hotline_threads),
        );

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

    async fn remove_duplicate_hotline_post(
        &self,
        ctx: &serenity::Context,
        message: &serenity::Message,
        notice: String,
    ) {
        if let Err(error) = message.delete(&ctx.http).await {
            eprintln!(
                "Failed to delete duplicate hotline post {}: {error}",
                message.id
            );
        }
        if let Err(error) = message
            .author
            .dm(&ctx.http, CreateMessage::new().content(notice))
            .await
        {
            eprintln!(
                "Failed to privately notify user {} about their duplicate hotline post: {error}",
                message.author.id
            );
        }
    }

    async fn delete_untracked_hotline_post(
        &self,
        ctx: &serenity::Context,
        thread_id: serenity::ChannelId,
        message: &serenity::Message,
    ) {
        if let Err(error) = thread_id.delete(&ctx.http).await {
            eprintln!("Failed to clean up untracked hotline thread {thread_id}: {error}");
        }
        if let Err(error) = message.delete(&ctx.http).await {
            eprintln!(
                "Failed to clean up untracked hotline post {}: {error}",
                message.id
            );
        }
        if let Err(error) = message
            .author
            .dm(
                &ctx.http,
                CreateMessage::new().content(
                    "I couldn't safely save your hotline report, so I removed it. Please submit it again.",
                ),
            )
            .await
        {
            eprintln!(
                "Failed to notify user {} about an unsaved hotline post: {error}",
                message.author.id
            );
        }
    }
}

fn spawn_hotline_timer(
    ctx: serenity::Context,
    hotline_channel_id: serenity::ChannelId,
    record: HotlineThreadRecord,
    mut events: tokio::sync::mpsc::UnboundedReceiver<HotlineTimerEvent>,
    store: Arc<HotlineStore>,
    active_threads: HotlineThreads,
) {
    tokio::spawn(async move {
        if record.resolved && record.notify_owner && !record.owner_notified {
            notify_resolved_owner(&ctx, &store, &record).await;
        }

        let delay = if record.paused {
            Duration::ZERO
        } else {
            match record.remaining_time() {
                Ok(delay) => delay,
                Err(error) => {
                    eprintln!(
                        "Failed to restore hotline timer for thread {}: {error}",
                        record.thread_id
                    );
                    return;
                }
            }
        };
        let decision = wait_for_hotline_cleanup(
            &mut events,
            record.paused,
            record.resolved,
            delay,
            HOTLINE_THREAD_DELETE_DELAY,
            HOTLINE_RESOLVED_DELETE_DELAY,
        )
        .await;

        let thread_id = serenity::ChannelId::new(record.thread_id);
        let starter_message_id = serenity::MessageId::new(record.starter_message_id);
        let cleanup_succeeded = match decision {
            HotlineCleanupDecision::Delete => {
                let mut succeeded = true;
                if let Err(error) = thread_id.delete(&ctx.http).await
                    && !is_not_found(&error)
                {
                    succeeded = false;
                    eprintln!("Failed to delete hotline thread {thread_id}: {error}");
                }
                if let Err(error) = hotline_channel_id
                    .delete_message(&ctx.http, starter_message_id)
                    .await
                    && !is_not_found(&error)
                {
                    succeeded = false;
                    eprintln!(
                        "Failed to delete hotline starter message {starter_message_id}: {error}"
                    );
                }
                succeeded
            }
            HotlineCleanupDecision::Keep => false,
        };

        if cleanup_succeeded && let Err(error) = store.remove(record.thread_id).await {
            eprintln!(
                "Failed to remove completed hotline thread {} from persistence: {error}",
                record.thread_id
            );
        }
        active_threads.lock().await.remove_thread(thread_id);
    });
}

async fn wait_for_hotline_cleanup(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<HotlineTimerEvent>,
    initially_paused: bool,
    initially_resolved: bool,
    initial_delay: Duration,
    inactivity_delay: Duration,
    resolved_delay: Duration,
) -> HotlineCleanupDecision {
    let mut paused = initially_paused;
    let mut resolved = initially_resolved;
    let mut deadline = tokio::time::Instant::now() + initial_delay;

    loop {
        if resolved {
            tokio::select! {
                biased;
                event = events.recv() => match event {
                    Some(HotlineTimerEvent::Resolve
                    | HotlineTimerEvent::Activity
                    | HotlineTimerEvent::Pause
                    | HotlineTimerEvent::Resume) => {}
                    None => return HotlineCleanupDecision::Keep,
                },
                _ = tokio::time::sleep_until(deadline) => return HotlineCleanupDecision::Delete,
            }
        } else if paused {
            match events.recv().await {
                Some(HotlineTimerEvent::Resolve) => {
                    resolved = true;
                    paused = false;
                    deadline = tokio::time::Instant::now() + resolved_delay;
                }
                Some(HotlineTimerEvent::Resume) => {
                    paused = false;
                    deadline = tokio::time::Instant::now() + inactivity_delay;
                }
                Some(HotlineTimerEvent::Activity | HotlineTimerEvent::Pause) => {}
                None => return HotlineCleanupDecision::Keep,
            }
            continue;
        }

        tokio::select! {
            biased;
            event = events.recv() => match event {
                Some(HotlineTimerEvent::Activity | HotlineTimerEvent::Resume) => {
                    deadline = tokio::time::Instant::now() + inactivity_delay;
                }
                Some(HotlineTimerEvent::Pause) => paused = true,
                Some(HotlineTimerEvent::Resolve) => {
                    resolved = true;
                    deadline = tokio::time::Instant::now() + resolved_delay;
                }
                None => return HotlineCleanupDecision::Keep,
            },
            _ = tokio::time::sleep_until(deadline) => return HotlineCleanupDecision::Delete,
        }
    }
}

fn is_not_found(error: &serenity::Error) -> bool {
    matches!(
        error,
        serenity::Error::Http(http_error)
            if http_error.status_code().is_some_and(|status| status.as_u16() == 404)
    )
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
                .edit(
                    ctx,
                    EditMessage::new()
                        .content(CONNECT_REQUIREMENT_NOTICE)
                        .embed(guide),
                )
                .await?;
            Ok((message.id, false))
        }
        None => {
            let message = bot_channel_id
                .send_message(
                    ctx,
                    CreateMessage::new()
                        .content(CONNECT_REQUIREMENT_NOTICE)
                        .embed(guide),
                )
                .await?;
            Ok((message.id, true))
        }
    }
}

// A stats problem is logged instead of returned so the other bot features keep working.
async fn start_stats_server(api_key: Option<String>, port: u16, store: Arc<PlayerStatsStore>) {
    let Some(api_key) = api_key else {
        eprintln!("STATS_SYNC_KEY is not set; the leaderboard will not receive updates");
        return;
    };
    match stats_server::bind(port).await {
        Ok(listener) => {
            println!("Waiting for Minecraft player stats on port {port}");
            tokio::spawn(async move {
                if let Err(error) = stats_server::serve(listener, store, api_key).await {
                    eprintln!("Player stats server stopped: {error}");
                }
            });
        }
        Err(error) => eprintln!("Failed to listen for player stats on port {port}: {error}"),
    }
}

pub async fn run(config: Config) -> Result<(), Error> {
    let locations = LocationStore::load("data/locations.json").await?;
    let connections = ConnectionStore::load("data/connections.json").await?;
    let hotline_store = Arc::new(HotlineStore::load("data/hotline_threads.json").await?);
    let player_stats = Arc::new(PlayerStatsStore::load("data/player_stats.json").await?);
    start_stats_server(
        config.stats_sync_key,
        config.stats_sync_port,
        Arc::clone(&player_stats),
    )
    .await;
    let bot_channel_id = serenity::ChannelId::new(config.bot_channel_id);
    let announcements_channel_id = serenity::ChannelId::new(config.announcements_channel_id);
    let hotline_channel_id = serenity::ChannelId::new(config.hotline_channel_id);
    let mut hotline_registry = HotlineThreadRegistry::default();
    let mut recovered_hotline_threads = Vec::new();
    for record in hotline_store.records().await {
        let thread_id = serenity::ChannelId::new(record.thread_id);
        let starter_message_id = serenity::MessageId::new(record.starter_message_id);
        let (sender, events) = tokio::sync::mpsc::unbounded_channel();
        hotline_registry.insert(thread_id, starter_message_id, sender);
        recovered_hotline_threads.push(HotlineTimerTask { record, events });
    }
    let hotline_threads = Arc::new(tokio::sync::Mutex::new(hotline_registry));
    let recovered_hotline_threads = Arc::new(tokio::sync::Mutex::new(recovered_hotline_threads));
    let bot_info_message_id = config.bot_info_message_id;
    let bot_data = Arc::new(BotData {
        trigger_app: TriggerApp::new(config.trigger_app_url, config.trigger_api_key),
        start_lock: tokio::sync::Mutex::new(()),
        connection_lock: tokio::sync::Mutex::new(()),
        bot_channel_id,
        announcements_channel_id,
        locations,
        connections,
        player_stats,
        command_guide: tokio::sync::RwLock::new(None),
    });

    let guild_id_override = config.guild_id;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![
                commands::help(),
                commands::status(),
                commands::leaderboard(),
                commands::lastseen(),
                commands::announce(),
                commands::connect(),
                commands::disconnect(),
                commands::start(),
                commands::locations(),
                commands::add_location(),
                commands::location_edit(),
                commands::location_delete(),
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
        hotline_store,
        recovered_hotline_threads,
    })
    .framework(framework)
    .await?;

    client.start().await?;
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/bot.rs"]
mod tests;
