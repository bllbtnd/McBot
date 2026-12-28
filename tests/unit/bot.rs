use super::{
    HOTLINE_THREAD_GUIDE, HotlineCleanupDecision, HotlineThreadRegistry, HotlineTimerEvent,
    build_command_guide, has_admin_permission, message_cleanup_delay, wait_for_hotline_cleanup,
};
use crate::commands;
use poise::serenity_prelude::{ChannelId, Permissions, UserId};
use std::time::Duration;

#[test]
fn bot_channel_messages_are_deleted_only_when_the_author_is_not_a_bot() {
    let bot_channel_id = ChannelId::new(123);
    let announcement_channel_id = ChannelId::new(789);

    assert_eq!(
        message_cleanup_delay(
            bot_channel_id,
            bot_channel_id,
            announcement_channel_id,
            false
        ),
        Some(Duration::from_secs(60))
    );
    assert_eq!(
        message_cleanup_delay(
            bot_channel_id,
            bot_channel_id,
            announcement_channel_id,
            true
        ),
        None
    );
}

#[test]
fn all_announcement_channel_messages_are_deleted_after_one_day() {
    let bot_channel_id = ChannelId::new(123);
    let announcement_channel_id = ChannelId::new(789);

    for author_is_bot in [false, true] {
        assert_eq!(
            message_cleanup_delay(
                announcement_channel_id,
                bot_channel_id,
                announcement_channel_id,
                author_is_bot
            ),
            Some(Duration::from_secs(24 * 60 * 60))
        );
    }

    assert_eq!(
        message_cleanup_delay(
            ChannelId::new(456),
            bot_channel_id,
            announcement_channel_id,
            false
        ),
        None
    );
}

#[test]
fn bot_channel_cleanup_takes_precedence_if_channels_match() {
    let shared_channel_id = ChannelId::new(123);

    assert_eq!(
        message_cleanup_delay(
            shared_channel_id,
            shared_channel_id,
            shared_channel_id,
            false
        ),
        Some(Duration::from_secs(60))
    );
    assert_eq!(
        message_cleanup_delay(
            shared_channel_id,
            shared_channel_id,
            shared_channel_id,
            true
        ),
        Some(Duration::from_secs(24 * 60 * 60))
    );
}

#[test]
fn other_channels_are_not_cleaned_up() {
    assert_eq!(
        message_cleanup_delay(
            ChannelId::new(456),
            ChannelId::new(123),
            ChannelId::new(789),
            false
        ),
        None
    );
}

#[tokio::test]
async fn hotline_thread_expires_after_inactivity() {
    let (_event_sender, mut events) = tokio::sync::mpsc::unbounded_channel();

    assert_eq!(
        wait_for_hotline_cleanup(
            &mut events,
            false,
            false,
            Duration::from_millis(10),
            Duration::from_millis(10),
            Duration::from_millis(10),
        )
        .await,
        HotlineCleanupDecision::Delete
    );
}

#[tokio::test]
async fn hotline_activity_resets_the_inactivity_timer() {
    let (event_sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let timer = tokio::spawn(async move {
        wait_for_hotline_cleanup(
            &mut events,
            false,
            false,
            Duration::from_millis(300),
            Duration::from_millis(300),
            Duration::from_millis(30),
        )
        .await
    });

    tokio::time::sleep(Duration::from_millis(200)).await;
    event_sender.send(HotlineTimerEvent::Activity).unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;

    assert!(!timer.is_finished());
    assert_eq!(timer.await.unwrap(), HotlineCleanupDecision::Delete);
}

#[tokio::test]
async fn eyes_pause_cleanup_and_removing_them_restarts_the_timer() {
    let (event_sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let timer = tokio::spawn(async move {
        wait_for_hotline_cleanup(
            &mut events,
            false,
            false,
            Duration::from_millis(120),
            Duration::from_millis(120),
            Duration::from_millis(30),
        )
        .await
    });

    tokio::time::sleep(Duration::from_millis(60)).await;
    event_sender.send(HotlineTimerEvent::Pause).unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(!timer.is_finished());

    event_sender.send(HotlineTimerEvent::Resume).unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert!(!timer.is_finished());
    assert_eq!(timer.await.unwrap(), HotlineCleanupDecision::Delete);
}

#[tokio::test]
async fn restored_paused_hotline_waits_until_resumed() {
    let (event_sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let timer = tokio::spawn(async move {
        wait_for_hotline_cleanup(
            &mut events,
            true,
            false,
            Duration::ZERO,
            Duration::from_millis(30),
            Duration::from_millis(30),
        )
        .await
    });

    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!timer.is_finished());
    event_sender.send(HotlineTimerEvent::Resume).unwrap();
    assert_eq!(timer.await.unwrap(), HotlineCleanupDecision::Delete);
}

#[tokio::test]
async fn checkmark_starts_the_one_hour_deletion_timer() {
    let (event_sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let timer = tokio::spawn(async move {
        wait_for_hotline_cleanup(
            &mut events,
            false,
            false,
            Duration::from_secs(24 * 60 * 60),
            Duration::from_secs(24 * 60 * 60),
            Duration::from_millis(30),
        )
        .await
    });

    event_sender.send(HotlineTimerEvent::Resolve).unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert!(!timer.is_finished());

    assert_eq!(timer.await.unwrap(), HotlineCleanupDecision::Delete);
}

#[tokio::test]
async fn restored_resolved_hotline_waits_for_its_saved_deadline() {
    let (_event_sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let timer = tokio::spawn(async move {
        wait_for_hotline_cleanup(
            &mut events,
            false,
            true,
            Duration::from_millis(30),
            Duration::from_millis(300),
            Duration::from_millis(30),
        )
        .await
    });

    tokio::time::sleep(Duration::from_millis(10)).await;
    assert!(!timer.is_finished());
    assert_eq!(timer.await.unwrap(), HotlineCleanupDecision::Delete);
}

#[test]
fn only_administrators_can_control_hotline_deletion_with_reactions() {
    assert!(has_admin_permission(Permissions::ADMINISTRATOR));
    assert!(!has_admin_permission(Permissions::MANAGE_MESSAGES));
}

#[test]
fn hotline_thread_registry_routes_messages_and_starter_reactions() {
    let thread_id = ChannelId::new(1);
    let starter_id = poise::serenity_prelude::MessageId::new(2);
    let (events, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    let mut registry = HotlineThreadRegistry::default();
    registry.insert(thread_id, starter_id, events);

    let activity = registry.event_sender_for_thread(thread_id).unwrap();
    activity.send(HotlineTimerEvent::Activity).unwrap();
    assert_eq!(receiver.try_recv(), Ok(HotlineTimerEvent::Activity));
    let (thread, _sender) = registry.thread_for_starter(starter_id).unwrap();
    assert_eq!(thread, thread_id);
    assert_eq!(registry.starter_for_thread(thread_id), Some(starter_id));
}

#[test]
fn hotline_thread_guide_explains_reports_images_and_expiration() {
    assert!(HOTLINE_THREAD_GUIDE.contains("what is broken or down"));
    assert!(HOTLINE_THREAD_GUIDE.contains("attach screenshots"));
    assert!(HOTLINE_THREAD_GUIDE.contains("Discord's Administrator permission"));
    assert!(HOTLINE_THREAD_GUIDE.contains("deleted after 24 hours"));
    assert!(HOTLINE_THREAD_GUIDE.contains("thread and its original post are deleted after 1 hour"));
    assert!(
        HOTLINE_THREAD_GUIDE.contains("Manually deleting either the thread or its original post")
    );
    assert!(HOTLINE_THREAD_GUIDE.contains("only one open hotline thread"));
}

#[test]
fn command_guide_lists_slash_commands_and_their_arguments() {
    let guide = build_command_guide(
        &[
            commands::help(),
            commands::status(),
            commands::connect(),
            commands::locations(),
            commands::add_location(),
            commands::location_edit(),
            commands::location_delete(),
        ],
        ChannelId::new(123),
        "McBot",
        UserId::new(456),
        "https://example.com/avatar.png",
        1_700_000_000,
        "This server",
    );
    let guide = serde_json::to_value(guide).unwrap();

    assert_eq!(guide["title"], "⛏️ Minecraft Server Bot | Command Guide");
    assert!(guide["description"].as_str().unwrap().contains("<#123>"));
    assert!(
        guide["fields"][0]["value"]
            .as_str()
            .unwrap()
            .contains("McBot")
    );
    assert!(
        guide["fields"][1]["value"]
            .as_str()
            .unwrap()
            .contains("Slash commands: **7**")
    );
    assert!(
        guide["description"]
            .as_str()
            .unwrap()
            .contains("only while Minecraft is running")
    );
    assert!(guide["description"].as_str().unwrap().contains("`/start`"));
    assert!(
        guide["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|field| field["name"] == "/locations"
                && field["value"].as_str().unwrap().contains("[dimension]"))
    );
    assert!(guide["fields"].as_array().unwrap().iter().any(|field| {
        field["name"] == "/location-add"
            && field["value"]
                .as_str()
                .unwrap()
                .contains("<name> <x> <y> <z> <dimension>")
    }));
    assert!(guide["fields"].as_array().unwrap().iter().any(|field| {
        field["name"] == "/location-edit"
            && field["value"]
                .as_str()
                .unwrap()
                .contains("<existing_name> <name> <x> <y> <z> <dimension>")
    }));
    assert!(guide["fields"].as_array().unwrap().iter().any(|field| {
        field["name"] == "/location-delete" && field["value"].as_str().unwrap().contains("<name>")
    }));
}
