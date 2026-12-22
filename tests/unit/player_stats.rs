use super::{PlayerStats, PlayerStatsStore, StatsSnapshot};
use std::{
    env, fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn test_path() -> PathBuf {
    let unique_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    env::temp_dir()
        .join(format!("mcbot-stats-{}-{unique_id}", std::process::id()))
        .join("player_stats.json")
}

fn player(uuid: &str, name: Option<&str>, deaths: u64) -> PlayerStats {
    PlayerStats {
        uuid: uuid.to_owned(),
        name: name.map(str::to_owned),
        mob_kills: 0,
        deaths,
        walk_cm: 0,
        play_ticks: 0,
    }
}

#[tokio::test]
async fn totals_survive_a_restart() {
    let path = test_path();
    let store = PlayerStatsStore::load(&path).await.unwrap();
    assert_eq!(store.snapshot().await, StatsSnapshot::default());

    store
        .replace(vec![player("a", Some("Alex"), 3)], 100)
        .await
        .unwrap();
    let reloaded = PlayerStatsStore::load(&path).await.unwrap();

    assert_eq!(reloaded.snapshot().await, store.snapshot().await);
    assert_eq!(reloaded.snapshot().await.updated_at, 100);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[tokio::test]
async fn a_known_name_is_kept_when_the_server_forgets_it() {
    let path = test_path();
    let store = PlayerStatsStore::load(&path).await.unwrap();
    store
        .replace(vec![player("a", Some("Alex"), 3)], 100)
        .await
        .unwrap();
    store
        .replace(vec![player("a", None, 4)], 200)
        .await
        .unwrap();

    assert_eq!(
        store.snapshot().await.players,
        [player("a", Some("Alex"), 4)]
    );
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[tokio::test]
async fn a_damaged_file_does_not_stop_the_bot() {
    let path = test_path();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{broken").unwrap();

    let store = PlayerStatsStore::load(&path).await.unwrap();

    assert!(store.snapshot().await.players.is_empty());
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
