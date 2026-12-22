use super::{HotlineReservation, HotlineStore, HotlineThreadRecord};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

static NEXT_TEST_DIRECTORY: AtomicU64 = AtomicU64::new(0);

fn test_path() -> (PathBuf, PathBuf) {
    let directory = std::env::temp_dir().join(format!(
        "mcbot-hotline-store-{}-{}",
        std::process::id(),
        NEXT_TEST_DIRECTORY.fetch_add(1, Ordering::Relaxed)
    ));
    (directory.join("data/hotline_threads.json"), directory)
}

async fn remove_test_directory(directory: &Path) {
    tokio::fs::remove_dir_all(directory).await.unwrap();
}

#[tokio::test]
async fn saves_and_reloads_thread_deadline_and_owner() {
    let (path, directory) = test_path();
    let store = HotlineStore::load(&path).await.unwrap();
    assert_eq!(store.reserve_owner(31).await, HotlineReservation::Reserved);
    let record = HotlineThreadRecord::new(11, 21, 31).unwrap();
    store.insert(record.clone()).await.unwrap();
    drop(store);

    let reloaded = HotlineStore::load(&path).await.unwrap();
    assert_eq!(reloaded.records().await, [record]);
    assert_eq!(
        reloaded.reserve_owner(31).await,
        HotlineReservation::AlreadyOpen(11)
    );
    remove_test_directory(&directory).await;
}

#[tokio::test]
async fn eyes_pause_persistently_and_removing_the_last_eye_resets_deadline() {
    let (path, directory) = test_path();
    let store = HotlineStore::load(&path).await.unwrap();
    store.reserve_owner(31).await;
    store
        .insert(HotlineThreadRecord::new(11, 21, 31).unwrap())
        .await
        .unwrap();

    assert!(store.add_eyes_reactor(11, 41).await.unwrap());
    assert!(!store.add_eyes_reactor(11, 42).await.unwrap());
    let paused_records = store.records().await;
    let paused = &paused_records[0];
    assert!(paused.paused);
    assert_eq!(paused.deadline_unix_ms, None);
    assert!(!store.remove_eyes_reactor(11, 41).await.unwrap());
    assert!(store.remove_eyes_reactor(11, 42).await.unwrap());
    let resumed_records = store.records().await;
    let resumed = &resumed_records[0];
    assert!(!resumed.paused);
    assert!(resumed.deadline_unix_ms.is_some());

    let reloaded = HotlineStore::load(&path).await.unwrap();
    assert!(!reloaded.records().await[0].paused);
    remove_test_directory(&directory).await;
}

#[tokio::test]
async fn resolved_state_is_persisted_and_frees_the_owner_for_a_new_report() {
    let (path, directory) = test_path();
    let store = HotlineStore::load(&path).await.unwrap();
    store.reserve_owner(31).await;
    store
        .insert(HotlineThreadRecord::new(11, 21, 31).unwrap())
        .await
        .unwrap();

    let resolved = store
        .mark_resolved(11, Duration::from_secs(60 * 60), true)
        .await
        .unwrap()
        .unwrap();
    assert!(resolved.resolved);
    assert!(resolved.notify_owner);
    assert!(!resolved.owner_notified);
    assert!(resolved.deadline_unix_ms.is_some());
    assert!(store.mark_owner_notified(11).await.unwrap());
    assert_eq!(store.reserve_owner(31).await, HotlineReservation::Reserved);
    store
        .insert(HotlineThreadRecord::new(12, 22, 31).unwrap())
        .await
        .unwrap();

    let reloaded = HotlineStore::load(&path).await.unwrap();
    assert_eq!(reloaded.records().await.len(), 2);
    assert!(reloaded.records().await.iter().any(|record| {
        record.thread_id == 11 && record.resolved && record.notify_owner && record.owner_notified
    }));
    remove_test_directory(&directory).await;
}
