use super::{Dimension, Location, LocationStore};
use std::{
    env,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn temporary_file_path() -> PathBuf {
    let unique_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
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
