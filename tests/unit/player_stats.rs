use super::{PlayerStats, PlayerStatsStore, StatsSnapshot};
use std::{
    collections::BTreeMap,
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
        last_login: None,
        last_logout: None,
        totals: BTreeMap::from([("deaths".to_owned(), deaths)]),
    }
}

#[tokio::test]
async fn totals_survive_a_restart() {
    let path = test_path();
    let store = PlayerStatsStore::load(&path).await.unwrap();
    assert_eq!(store.snapshot().await, StatsSnapshot::default());

    store
        .replace(vec![player("a", Some("Alex"), 3)], vec![], 100)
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
        .replace(vec![player("a", Some("Alex"), 3)], vec![], 100)
        .await
        .unwrap();
    store
        .replace(vec![player("a", None, 4)], vec![], 200)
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

#[tokio::test]
async fn data_saved_by_the_previous_version_still_loads() {
    let path = test_path();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"{"updated_at":100,"players":[{"uuid":"a","name":"Alex","mob_kills":1,"deaths":2,"walk_cm":3,"play_ticks":4}]}"#,
    )
    .unwrap();

    let snapshot = PlayerStatsStore::load(&path)
        .await
        .unwrap()
        .snapshot()
        .await;

    assert_eq!(snapshot.players[0].name.as_deref(), Some("Alex"));
    assert_eq!(snapshot.players[0].total("deaths"), 2);
    assert_eq!(snapshot.players[0].total("jumps"), 0);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[tokio::test]
async fn activity_survives_replacement_and_is_saved() {
    let path = test_path();
    let store = PlayerStatsStore::load(&path).await.unwrap();
    store
        .replace(vec![player("a", Some("Alex"), 3)], vec![], 120)
        .await
        .unwrap();
    store
        .replace(
            vec![player("a", Some("Alex"), 3)],
            vec![
                super::ActivityUpdate {
                    uuid: "a".to_owned(),
                    kind: super::ActivityKind::Join,
                    timestamp: 100,
                },
                super::ActivityUpdate {
                    uuid: "a".to_owned(),
                    kind: super::ActivityKind::Leave,
                    timestamp: 110,
                },
            ],
            130,
        )
        .await
        .unwrap();
    store
        .replace(vec![player("a", None, 4)], vec![], 200)
        .await
        .unwrap();

    let reloaded = PlayerStatsStore::load(&path).await.unwrap();
    assert_eq!(reloaded.snapshot().await.players[0].last_login, Some(100));
    assert_eq!(reloaded.snapshot().await.players[0].last_logout, Some(110));
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
