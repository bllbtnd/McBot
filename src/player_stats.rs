//! Keeps the latest all-time player totals sent by the Minecraft server.

use crate::Error;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    io::{self, ErrorKind},
    path::PathBuf,
};
use tokio::sync::RwLock;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct PlayerStats {
    pub uuid: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_login: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_logout: Option<u64>,
    /// Every total the script sends, by name. A total that is missing counts as zero, so the bot
    /// also accepts data from an older script.
    #[serde(flatten)]
    pub totals: BTreeMap<String, u64>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Join,
    Leave,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ActivityUpdate {
    pub uuid: String,
    pub kind: ActivityKind,
    pub timestamp: u64,
}

impl PlayerStats {
    pub fn total(&self, key: &str) -> u64 {
        self.totals.get(key).copied().unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct StatsSnapshot {
    pub updated_at: u64,
    pub players: Vec<PlayerStats>,
}

pub struct PlayerStatsStore {
    path: PathBuf,
    snapshot: RwLock<StatsSnapshot>,
}

impl PlayerStatsStore {
    pub async fn load(path: impl Into<PathBuf>) -> Result<Self, Error> {
        let path = path.into();
        let snapshot = match tokio::fs::read_to_string(&path).await {
            // The Minecraft server sends everything again, so a damaged copy is safe to drop.
            Ok(contents) => serde_json::from_str(&contents).unwrap_or_else(|error| {
                eprintln!("Ignoring unreadable player stats file: {error}");
                StatsSnapshot::default()
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => StatsSnapshot::default(),
            Err(error) => return Err(error.into()),
        };

        Ok(Self {
            path,
            snapshot: RwLock::new(snapshot),
        })
    }

    pub async fn snapshot(&self) -> StatsSnapshot {
        self.snapshot.read().await.clone()
    }

    /// Replaces the saved totals. Names already known are kept if the server no longer has them.
    pub async fn replace(
        &self,
        mut players: Vec<PlayerStats>,
        activity: Vec<ActivityUpdate>,
        updated_at: u64,
    ) -> Result<(), Error> {
        let mut current = self.snapshot.write().await;
        let known_names = current
            .players
            .iter()
            .map(|player| (player.uuid.as_str(), player))
            .collect::<HashMap<_, _>>();
        for player in &mut players {
            if let Some(known) = known_names.get(player.uuid.as_str()) {
                if player.name.is_none() {
                    player.name.clone_from(&known.name);
                }
                player.last_login = player.last_login.max(known.last_login);
                player.last_logout = player.last_logout.max(known.last_logout);
            }
        }

        for update in activity {
            if let Some(player) = players.iter_mut().find(|p| p.uuid == update.uuid) {
                let last_event = match update.kind {
                    ActivityKind::Join => &mut player.last_login,
                    ActivityKind::Leave => &mut player.last_logout,
                };
                *last_event = Some((*last_event).unwrap_or_default().max(update.timestamp));
            }
        }

        let updated = StatsSnapshot {
            updated_at,
            players,
        };
        self.save(&updated).await?;
        *current = updated;
        Ok(())
    }

    async fn save(&self, snapshot: &StatsSnapshot) -> Result<(), io::Error> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            tokio::fs::create_dir_all(parent).await?;
        }

        let contents = serde_json::to_vec_pretty(snapshot)?;
        let temporary_path = self.path.with_extension("json.tmp");
        tokio::fs::write(&temporary_path, contents).await?;
        tokio::fs::rename(temporary_path, &self.path).await
    }
}

#[cfg(test)]
#[path = "../tests/unit/player_stats.rs"]
mod tests;
