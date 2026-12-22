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
    /// Every total the script sends, by name. A total that is missing counts as zero, so the bot
    /// also accepts data from an older script.
    #[serde(flatten)]
    pub totals: BTreeMap<String, u64>,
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
        updated_at: u64,
    ) -> Result<(), Error> {
        let mut current = self.snapshot.write().await;
        let known_names = current
            .players
            .iter()
            .filter_map(|player| Some((player.uuid.as_str(), player.name.as_ref()?)))
            .collect::<HashMap<_, _>>();
        for player in &mut players {
            if player.name.is_none() {
                player.name = known_names
                    .get(player.uuid.as_str())
                    .map(|name| (*name).clone());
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
