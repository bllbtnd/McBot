use super::{PlayerStatsStore, bind, serve};
use reqwest::{Client, StatusCode};
use std::{
    env, fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const KEY: &str = "test-key";
const ALEX: &str = "aaaaaaaa-0000-0000-0000-000000000000";
const STEVE: &str = "bbbbbbbb-0000-0000-0000-000000000000";

fn test_dir() -> PathBuf {
    let unique_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    env::temp_dir().join(format!(
        "mcbot-stats-server-{}-{unique_id}",
        std::process::id()
    ))
}

async fn start_server(dir: &Path) -> (String, Arc<PlayerStatsStore>) {
    let store = Arc::new(
        PlayerStatsStore::load(dir.join("player_stats.json"))
            .await
            .unwrap(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(serve(listener, Arc::clone(&store), KEY.to_owned()));
    (url, store)
}

async fn put(url: &str, key: &str, body: &str) -> StatusCode {
    Client::new()
        .put(format!("{url}/api/player-stats"))
        .bearer_auth(key)
        .header("content-type", "application/json")
        .body(body.to_owned())
        .send()
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn only_valid_updates_with_the_right_key_are_saved() {
    let dir = test_dir();
    let (url, store) = start_server(&dir).await;
    let update = r#"{"players":[{"uuid":"a","name":"Alex","mob_kills":1,"deaths":2,"walk_cm":3,"play_ticks":4}]}"#;

    assert_eq!(
        put(&url, "wrong-ke", update).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(put(&url, "", update).await, StatusCode::UNAUTHORIZED);
    assert!(store.snapshot().await.players.is_empty());
    let script_url = format!("{url}/api/stats-script");
    let refused = reqwest::get(&script_url).await.unwrap();
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
    let served = Client::new()
        .get(&script_url)
        .bearer_auth(KEY)
        .send()
        .await
        .unwrap();
    assert_eq!(served.text().await.unwrap(), super::SYNC_SCRIPT);

    assert_eq!(put(&url, KEY, update).await, StatusCode::NO_CONTENT);
    assert_eq!(
        put(&url, KEY, r#"{"players":[]}"#).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert!(put(&url, KEY, "{broken").await.is_client_error());

    let snapshot = store.snapshot().await;
    assert_eq!(snapshot.players[0].name.as_deref(), Some("Alex"));
    assert_eq!(snapshot.players[0].deaths, 2);
    assert!(snapshot.updated_at > 0);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn listener_accepts_ipv4_connections() {
    let port = bind(0).await.unwrap().local_addr().unwrap().port();
    let listener = bind(port).await.unwrap();

    tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    drop(listener);
}

/// Reads the documented start command, replacing only the Minecraft server itself.
fn documented_start_command() -> String {
    let readme = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).unwrap();
    let command = readme
        .lines()
        .find_map(|line| line.trim().strip_prefix("/bin/bash -c \""))
        .and_then(|line| line.strip_suffix('"'))
        .unwrap();
    assert!(command.contains("exec /image/scripts/start"));
    command.replace("exec /image/scripts/start", "exec sleep 30")
}

async fn run_sync_script(stats_folder: &str) {
    let dir = test_dir();
    let (url, store) = start_server(&dir).await;
    let data = dir.join("minecraft");
    let stats = data.join("my world").join(stats_folder);
    fs::create_dir_all(&stats).unwrap();
    fs::write(data.join("server.properties"), "level-name=my world\r\n").unwrap();
    fs::write(
        data.join("usercache.json"),
        format!(r#"[{{"name":"Alex","uuid":"{ALEX}","expiresOn":"2020-01-01 00:00:00 +0000"}}]"#),
    )
    .unwrap();
    fs::write(
        stats.join(format!("{ALEX}.json")),
        r#"{"stats":{"minecraft:custom":{"minecraft:mob_kills":7,"minecraft:walk_one_cm":100,"minecraft:play_time":72000}},"DataVersion":1}"#,
    )
    .unwrap();
    fs::write(
        stats.join(format!("{STEVE}.json")),
        r#"{"stats":{},"DataVersion":1}"#,
    )
    .unwrap();
    fs::write(stats.join("broken.json"), "{\"stats\":").unwrap();

    let mut script = Command::new("bash")
        .arg("-c")
        .arg(documented_start_command())
        .process_group(0)
        .env("STATS_DATA_DIR", &data)
        .env("STATS_SYNC_URL", &url)
        .env("STATS_SYNC_KEY", format!("{KEY}\n"))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if !store.snapshot().await.players.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // The sender runs in the background, so stop the whole group this test started.
    Command::new("kill")
        .args(["--", &format!("-{}", script.id())])
        .status()
        .unwrap();
    script.wait().unwrap();

    let players = store.snapshot().await.players;
    assert_eq!(players.len(), 2);
    assert_eq!(players[0].uuid, ALEX);
    assert_eq!(players[0].name.as_deref(), Some("Alex"));
    assert_eq!(
        (
            players[0].mob_kills,
            players[0].deaths,
            players[0].walk_cm,
            players[0].play_ticks
        ),
        (7, 0, 100, 72_000)
    );
    assert_eq!(players[1].name, None);
    fs::remove_dir_all(dir).unwrap();
}

// These need jq, which the Docker build image does not have.
#[tokio::test]
#[ignore = "requires bash, curl and jq"]
async fn sync_script_sends_stats_from_the_old_folder() {
    run_sync_script("stats").await;
}

#[tokio::test]
#[ignore = "requires bash, curl and jq"]
async fn sync_script_sends_stats_from_the_new_folder() {
    run_sync_script("players/stats").await;
}
