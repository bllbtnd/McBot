use super::{Dimension, EditLocationResult, Location, LocationStore};
use std::{
    env,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

fn temporary_file_path() -> PathBuf {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let unique_id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    env::temp_dir().join(format!(
        "mcbot-locations-{}-{unique_id}.json",
        std::process::id()
    ))
}

#[tokio::test]
async fn adding_locations_normalizes_names_rejects_duplicates_and_persists() {
    let path = temporary_file_path();
    let location = Location {
        name: "  main   BASE ".to_string(),
        coordinates: [120, 64, -300],
        dimension: Dimension::Overworld,
    };

    let store = LocationStore::load(&path).await.unwrap();
    assert!(store.add(location.clone()).await.unwrap());
    assert!(
        !store
            .add(Location {
                name: "MAIN BASE".to_string(),
                ..location.clone()
            })
            .await
            .unwrap()
    );

    let reloaded_store = LocationStore::load(&path).await.unwrap();
    assert_eq!(
        reloaded_store.list().await,
        vec![Location {
            name: "Main Base".to_string(),
            ..location
        }]
    );

    tokio::fs::remove_file(path).await.unwrap();
}

#[tokio::test]
async fn loading_duplicate_names_fails() {
    let path = temporary_file_path();
    tokio::fs::write(
        &path,
        r#"[
            {"name":"Main Base","coordinates":[0,64,0],"dimension":"overworld"},
            {"name":" main   base ","coordinates":[1,64,1],"dimension":"nether"}
        ]"#,
    )
    .await
    .unwrap();

    assert!(LocationStore::load(&path).await.is_err());

    tokio::fs::remove_file(path).await.unwrap();
}

#[tokio::test]
async fn editing_and_deleting_locations_persist_and_reject_duplicate_names() {
    let path = temporary_file_path();
    let store = LocationStore::load(&path).await.unwrap();
    let first = Location {
        name: "Main Base".to_string(),
        coordinates: [0, 64, 0],
        dimension: Dimension::Overworld,
    };
    let second = Location {
        name: "Nether Hub".to_string(),
        coordinates: [10, 70, 10],
        dimension: Dimension::Nether,
    };
    assert!(store.add(first).await.unwrap());
    assert!(store.add(second.clone()).await.unwrap());

    assert!(matches!(
        store
            .edit(
                "main base",
                Location {
                    name: "  end   Base ".to_string(),
                    coordinates: [1, 2, 3],
                    dimension: Dimension::End,
                }
            )
            .await
            .unwrap(),
        EditLocationResult::Updated
    ));
    assert!(matches!(
        store
            .edit(
                "End Base",
                Location {
                    name: "nether hub".to_string(),
                    coordinates: [4, 5, 6],
                    dimension: Dimension::Overworld,
                }
            )
            .await
            .unwrap(),
        EditLocationResult::NameAlreadyExists
    ));
    assert!(store.delete(" END BASE ").await.unwrap());
    assert!(!store.delete("missing").await.unwrap());

    let reloaded_store = LocationStore::load(&path).await.unwrap();
    assert_eq!(reloaded_store.list().await, vec![second]);
    tokio::fs::remove_file(path).await.unwrap();
}
