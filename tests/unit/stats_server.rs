use super::{PlayerStatsStore, bind, serve};
use reqwest::{Client, StatusCode};
use std::{
    collections::BTreeMap,
    env, fs,
    os::unix::{fs::MetadataExt, process::CommandExt},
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
    let update = r#"{"players":[{"uuid":"a","name":"Alex","mob_kills":1,"deaths":2,"walk_cm":3,"play_ticks":4}],"activity":[{"uuid":"a","kind":"join","timestamp":123}]}"#;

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
    assert_eq!(snapshot.players[0].total("deaths"), 2);
    assert_eq!(snapshot.players[0].last_login, Some(123));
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

fn spawn_sync_script(data: &Path, url: &str) -> std::process::Child {
    Command::new("bash")
        .arg("-c")
        .arg(documented_start_command())
        .process_group(0)
        .env("STATS_DATA_DIR", data)
        .env("STATS_SYNC_URL", url)
        .env("STATS_SYNC_KEY", format!("{KEY}\n"))
        .env("STATS_SYNC_INTERVAL", "0.1")
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

fn stop_sync_script(mut script: std::process::Child) {
    Command::new("kill")
        .args(["--", &format!("-{}", script.id())])
        .status()
        .unwrap();
    script.wait().unwrap();
}

async fn run_sync_script(stats_folder: &str) {
    let dir = test_dir();
    let (url, store) = start_server(&dir).await;
    let data = dir.join("minecraft");
    let stats = data.join("my world").join(stats_folder);
    let logs = data.join("logs");
    fs::create_dir_all(&stats).unwrap();
    fs::create_dir_all(&logs).unwrap();
    fs::write(logs.join("latest.log"), "").unwrap();
    fs::write(data.join("server.properties"), "level-name=my world\r\n").unwrap();
    fs::write(
        data.join("usercache.json"),
        format!(r#"[{{"name":"Alex","uuid":"{ALEX}","expiresOn":"2020-01-01 00:00:00 +0000"}}]"#),
    )
    .unwrap();
    fs::write(
        stats.join(format!("{ALEX}.json")),
        r#"{"stats":{
            "minecraft:custom":{"minecraft:play_time":72000,"minecraft:mob_kills":7,"minecraft:player_kills":2,
                "minecraft:damage_dealt":40,"minecraft:damage_taken":60,"minecraft:walk_one_cm":100,
                "minecraft:sprint_one_cm":50,"minecraft:aviate_one_cm":25,"minecraft:fall_one_cm":999,
                "minecraft:jump":8,"minecraft:fish_caught":9,"minecraft:animals_bred":10,"minecraft:traded_with_villager":11},
            "minecraft:mined":{"minecraft:stone":20,"minecraft:diamond_ore":1,"minecraft:deepslate_diamond_ore":3},
            "minecraft:crafted":{"minecraft:torch":4,"minecraft:stick":5}},"DataVersion":1}"#,
    )
    .unwrap();
    fs::write(
        stats.join(format!("{STEVE}.json")),
        r#"{"stats":{},"DataVersion":1}"#,
    )
    .unwrap();
    fs::write(stats.join("broken.json"), "{\"stats\":").unwrap();

    let script = spawn_sync_script(&data, &url);
    for _ in 0..100 {
        if !store.snapshot().await.players.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    for _ in 0..100 {
        if data.join(".mcbot-log-cursor").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let time = "12:34:56";
    fs::write(
        logs.join("latest.log"),
        format!(
            "[{time}] [Server thread/INFO]: System chat: Alex joined the game\n[{time}] [Server thread/INFO]: System chat: Alex left the game\n"
        ),
    )
    .unwrap();
    for _ in 0..100 {
        if store
            .snapshot()
            .await
            .players
            .first()
            .is_some_and(|player| player.last_logout.is_some())
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    stop_sync_script(script);

    let players = store.snapshot().await.players;
    assert_eq!(players.len(), 2);
    assert_eq!(players[0].uuid, ALEX);
    assert_eq!(players[0].name.as_deref(), Some("Alex"));
    assert!(players[0].last_login.is_some());
    assert!(players[0].last_logout.is_some());
    let expected = [
        ("play_ticks", 72_000),
        ("mob_kills", 7),
        ("player_kills", 2),
        ("deaths", 0),
        ("damage_dealt", 40),
        ("damage_taken", 60),
        ("blocks_mined", 24),
        ("diamond_ore_mined", 4),
        ("items_crafted", 9),
        ("travel_cm", 175),
        ("walk_cm", 100),
        ("elytra_cm", 25),
        ("jumps", 8),
        ("fish_caught", 9),
        ("animals_bred", 10),
        ("villager_trades", 11),
    ]
    .map(|(key, total)| (key.to_owned(), total));
    assert_eq!(players[0].totals, BTreeMap::from(expected));
    // A player with no stats still gets a zero for each one.
    assert!(players[1].totals.values().all(|total| *total == 0));
    assert_eq!(players[1].name, None);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[ignore = "requires bash, curl and jq"]
async fn sync_script_tracks_activity_before_player_stats_exist() {
    let dir = test_dir();
    let (url, store) = start_server(&dir).await;
    let data = dir.join("minecraft");
    let stats = data.join("my world").join("stats");
    let logs = data.join("logs");
    fs::create_dir_all(&stats).unwrap();
    fs::create_dir_all(&logs).unwrap();
    fs::write(logs.join("latest.log"), "").unwrap();
    fs::write(data.join("server.properties"), "level-name=my world\n").unwrap();
    fs::write(
        data.join("usercache.json"),
        format!(r#"[{{"name":"Alex","uuid":"{ALEX}"}}]"#),
    )
    .unwrap();

    let script = spawn_sync_script(&data, &url);
    for _ in 0..100 {
        if data.join(".mcbot-log-cursor").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let cursor_initialized = data.join(".mcbot-log-cursor").exists();
    stop_sync_script(script);
    assert!(cursor_initialized);

    fs::write(
        logs.join("latest.log"),
        "[09:26:33] [Server thread/INFO]: System chat: Alex joined the game\n\
         [09:26:38] [Server thread/INFO]: System chat: Alex left the game\n",
    )
    .unwrap();
    fs::write(stats.join(format!("{ALEX}.json")), r#"{"stats":{}}"#).unwrap();

    let script = spawn_sync_script(&data, &url);
    for _ in 0..100 {
        if store
            .snapshot()
            .await
            .players
            .first()
            .is_some_and(|player| player.last_logout.is_some())
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    stop_sync_script(script);

    let players = store.snapshot().await.players;
    assert_eq!(players.len(), 1);
    assert_eq!(players[0].name.as_deref(), Some("Alex"));
    assert!(players[0].last_login.is_some());
    assert!(players[0].last_logout.is_some());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[ignore = "requires bash, curl and jq"]
async fn sync_script_reads_the_first_log_created_after_startup() {
    let dir = test_dir();
    let (url, store) = start_server(&dir).await;
    let data = dir.join("minecraft");
    let stats = data.join("my world").join("stats");
    let logs = data.join("logs");
    fs::create_dir_all(&stats).unwrap();
    fs::create_dir_all(&logs).unwrap();
    fs::write(data.join("server.properties"), "level-name=my world\n").unwrap();
    fs::write(data.join(".mcbot-log-cursor"), "123 456\n").unwrap();
    fs::write(
        data.join("usercache.json"),
        format!(r#"[{{"name":"Alex","uuid":"{ALEX}"}}]"#),
    )
    .unwrap();
    fs::write(stats.join(format!("{ALEX}.json")), r#"{"stats":{}}"#).unwrap();

    let script = spawn_sync_script(&data, &url);
    for _ in 0..100 {
        if !store.snapshot().await.players.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    fs::write(
        logs.join("latest.log"),
        "[09:26:33] [Server thread/INFO]: System chat: Alex joined the game\n\
         [09:26:38] [Server thread/INFO]: System chat: Alex left the game\n",
    )
    .unwrap();
    for _ in 0..100 {
        if store
            .snapshot()
            .await
            .players
            .first()
            .is_some_and(|player| player.last_logout.is_some())
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    stop_sync_script(script);

    let players = store.snapshot().await.players;
    assert_eq!(players.len(), 1);
    assert_eq!(players[0].name.as_deref(), Some("Alex"));
    assert!(players[0].last_login.is_some());
    assert!(players[0].last_logout.is_some());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[ignore = "requires bash, curl and jq"]
async fn sync_script_rewinds_when_latest_log_is_rewritten_past_the_cursor() {
    let dir = test_dir();
    let (url, store) = start_server(&dir).await;
    let data = dir.join("minecraft");
    let stats = data.join("my world").join("stats");
    let logs = data.join("logs");
    fs::create_dir_all(&stats).unwrap();
    fs::create_dir_all(&logs).unwrap();
    fs::write(data.join("server.properties"), "level-name=my world\n").unwrap();
    fs::write(
        data.join("usercache.json"),
        format!(r#"[{{"name":"Alex","uuid":"{ALEX}"}}]"#),
    )
    .unwrap();
    fs::write(stats.join(format!("{ALEX}.json")), r#"{"stats":{}}"#).unwrap();

    let log_file = logs.join("latest.log");
    let log_contents = format!(
        "[12:34:50] [Server thread/INFO]: System chat: Alex joined the game\n\
         [12:34:55] [Server thread/INFO]: System chat: Alex left the game\n{}",
        "x".repeat(8192)
    );
    fs::write(&log_file, log_contents).unwrap();
    let inode = fs::metadata(&log_file).unwrap().ino();
    fs::write(
        data.join(".mcbot-log-cursor"),
        format!("{inode} 4096 stale-signature\n"),
    )
    .unwrap();

    let script = spawn_sync_script(&data, &url);
    for _ in 0..100 {
        if store
            .snapshot()
            .await
            .players
            .first()
            .is_some_and(|player| player.last_logout.is_some())
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    stop_sync_script(script);

    let players = store.snapshot().await.players;
    assert_eq!(players.len(), 1);
    assert_eq!(players[0].name.as_deref(), Some("Alex"));
    assert!(players[0].last_login.is_some());
    assert!(players[0].last_logout.is_some());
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
