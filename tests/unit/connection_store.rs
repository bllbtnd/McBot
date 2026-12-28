use super::{ConnectionResult, ConnectionStore, valid_minecraft_username};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

fn test_path() -> (PathBuf, PathBuf) {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let directory = std::env::temp_dir().join(format!(
        "mcbot-connections-{}-{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    ));
    (directory.join("data/connections.json"), directory)
}

#[tokio::test]
async fn connections_persist_and_prevent_relinking_or_duplicate_minecraft_names() {
    let (path, directory) = test_path();
    let store = ConnectionStore::load(&path).await.unwrap();

    assert_eq!(
        store.link(31, "discord-one", "Player_1").await.unwrap(),
        ConnectionResult::Connected
    );
    assert_eq!(
        store.link(31, "discord-one", "OtherPlayer").await.unwrap(),
        ConnectionResult::DiscordAlreadyConnected
    );
    assert_eq!(
        store.link(32, "discord-two", "player_1").await.unwrap(),
        ConnectionResult::MinecraftAlreadyConnected
    );

    drop(store);
    let reloaded = ConnectionStore::load(&path).await.unwrap();
    assert_eq!(
        reloaded
            .link(31, "updated-discord-name", "player_1")
            .await
            .unwrap(),
        ConnectionResult::AlreadyConnected
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&tokio::fs::read(&path).await.unwrap()).unwrap();
    assert_eq!(saved[0]["discord_user_id"], 31);
    assert_eq!(saved[0]["discord_username"], "updated-discord-name");
    assert_eq!(saved[0]["minecraft_username"], "Player_1");

    tokio::fs::remove_dir_all(directory).await.unwrap();
}

#[tokio::test]
async fn connections_can_be_found_by_discord_username_and_removed_persistently() {
    let (path, directory) = test_path();
    let store = ConnectionStore::load(&path).await.unwrap();
    store.link(31, "DiscordName", "Player_1").await.unwrap();

    let matches = store.find_by_discord_username("discordname").await;
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].minecraft_username, "Player_1");
    assert_eq!(store.remove(31).await.unwrap().unwrap(), matches[0]);
    assert!(
        store
            .find_by_discord_username("DiscordName")
            .await
            .is_empty()
    );

    drop(store);
    assert!(
        ConnectionStore::load(&path)
            .await
            .unwrap()
            .find_by_discord_username("DiscordName")
            .await
            .is_empty()
    );
    tokio::fs::remove_dir_all(directory).await.unwrap();
}

#[tokio::test]
async fn minecraft_username_is_found_only_for_the_linked_discord_account() {
    let (path, directory) = test_path();
    let store = ConnectionStore::load(&path).await.unwrap();
    store.link(31, "discord-one", "Player_1").await.unwrap();
    store.link(32, "discord-two", "Player_2").await.unwrap();

    assert_eq!(
        store.minecraft_username(32).await.as_deref(),
        Some("Player_2")
    );
    assert_eq!(store.minecraft_username(33).await, None);

    store.remove(32).await.unwrap();
    assert_eq!(store.minecraft_username(32).await, None);

    tokio::fs::remove_dir_all(directory).await.unwrap();
}

#[test]
fn minecraft_names_match_java_username_rules() {
    assert!(valid_minecraft_username("abc"));
    assert!(valid_minecraft_username("a123456789012345"));
    assert!(!valid_minecraft_username("ab"));
    assert!(!valid_minecraft_username("a1234567890123456"));
    assert!(!valid_minecraft_username("Player Name"));
    assert!(!valid_minecraft_username("Pläyer"));
}
