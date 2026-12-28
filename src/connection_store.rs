//! Persists one-to-one Discord and Minecraft username connections.

use crate::Error;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    io::{self, ErrorKind},
    path::PathBuf,
};
use tokio::sync::RwLock;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Connection {
    pub discord_user_id: u64,
    pub discord_username: String,
    pub minecraft_username: String,
}

pub struct ConnectionStore {
    path: PathBuf,
    connections: RwLock<Vec<Connection>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionResult {
    Connected,
    AlreadyConnected,
    DiscordAlreadyConnected,
    MinecraftAlreadyConnected,
}

impl ConnectionStore {
    pub async fn load(path: impl Into<PathBuf>) -> Result<Self, Error> {
        let path = path.into();
        let connections: Vec<Connection> = match tokio::fs::read_to_string(&path).await {
            Ok(contents) => serde_json::from_str(&contents)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };

        let mut discord_ids = HashSet::with_capacity(connections.len());
        let mut minecraft_names = HashSet::with_capacity(connections.len());
        for connection in &connections {
            if !valid_minecraft_username(&connection.minecraft_username)
                || !discord_ids.insert(connection.discord_user_id)
                || !minecraft_names.insert(connection.minecraft_username.to_ascii_lowercase())
            {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "saved connections contain an invalid or duplicate account",
                )
                .into());
            }
        }

        Ok(Self {
            path,
            connections: RwLock::new(connections),
        })
    }

    pub async fn link(
        &self,
        discord_user_id: u64,
        discord_username: &str,
        minecraft_username: &str,
    ) -> Result<ConnectionResult, Error> {
        if !valid_minecraft_username(minecraft_username) {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "Minecraft username must be 3–16 ASCII letters, numbers, or underscores",
            )
            .into());
        }

        let mut connections = self.connections.write().await;
        if let Some(existing) = connections
            .iter()
            .find(|connection| connection.discord_user_id == discord_user_id)
        {
            if !existing
                .minecraft_username
                .eq_ignore_ascii_case(minecraft_username)
            {
                return Ok(ConnectionResult::DiscordAlreadyConnected);
            }

            if connections.iter().any(|connection| {
                connection.discord_user_id != discord_user_id
                    && connection
                        .minecraft_username
                        .eq_ignore_ascii_case(minecraft_username)
            }) {
                return Ok(ConnectionResult::MinecraftAlreadyConnected);
            }

            let mut updated_connections = connections.clone();
            if let Some(existing) = updated_connections
                .iter_mut()
                .find(|connection| connection.discord_user_id == discord_user_id)
            {
                existing.discord_username = discord_username.to_owned();
            }
            if updated_connections != *connections {
                self.save(&updated_connections).await?;
                *connections = updated_connections;
            }
            return Ok(ConnectionResult::AlreadyConnected);
        }

        if connections.iter().any(|connection| {
            connection
                .minecraft_username
                .eq_ignore_ascii_case(minecraft_username)
        }) {
            return Ok(ConnectionResult::MinecraftAlreadyConnected);
        }

        let mut updated_connections = connections.clone();
        updated_connections.push(Connection {
            discord_user_id,
            discord_username: discord_username.to_owned(),
            minecraft_username: minecraft_username.to_owned(),
        });
        self.save(&updated_connections).await?;
        *connections = updated_connections;
        Ok(ConnectionResult::Connected)
    }

    pub async fn can_link(
        &self,
        discord_user_id: u64,
        minecraft_username: &str,
    ) -> ConnectionResult {
        let connections = self.connections.read().await;
        if let Some(existing) = connections
            .iter()
            .find(|connection| connection.discord_user_id == discord_user_id)
        {
            return if existing
                .minecraft_username
                .eq_ignore_ascii_case(minecraft_username)
            {
                ConnectionResult::AlreadyConnected
            } else {
                ConnectionResult::DiscordAlreadyConnected
            };
        }
        if connections.iter().any(|connection| {
            connection
                .minecraft_username
                .eq_ignore_ascii_case(minecraft_username)
        }) {
            return ConnectionResult::MinecraftAlreadyConnected;
        }
        ConnectionResult::Connected
    }

    pub async fn minecraft_username(&self, discord_user_id: u64) -> Option<String> {
        self.connections
            .read()
            .await
            .iter()
            .find(|connection| connection.discord_user_id == discord_user_id)
            .map(|connection| connection.minecraft_username.clone())
    }

    pub async fn find_by_discord_username(&self, discord_username: &str) -> Vec<Connection> {
        self.connections
            .read()
            .await
            .iter()
            .filter(|connection| {
                connection
                    .discord_username
                    .eq_ignore_ascii_case(discord_username)
            })
            .cloned()
            .collect()
    }

    pub async fn remove(&self, discord_user_id: u64) -> Result<Option<Connection>, Error> {
        let mut connections = self.connections.write().await;
        let Some(index) = connections
            .iter()
            .position(|connection| connection.discord_user_id == discord_user_id)
        else {
            return Ok(None);
        };

        let mut updated_connections = connections.clone();
        let removed = updated_connections.remove(index);
        self.save(&updated_connections).await?;
        *connections = updated_connections;
        Ok(Some(removed))
    }

    async fn save(&self, connections: &[Connection]) -> Result<(), Error> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            tokio::fs::create_dir_all(parent).await?;
        }

        let contents = serde_json::to_vec_pretty(connections)?;
        let temporary_path = self.path.with_extension("json.tmp");
        tokio::fs::write(&temporary_path, contents).await?;
        tokio::fs::rename(temporary_path, &self.path).await?;
        Ok(())
    }
}

pub fn valid_minecraft_username(username: &str) -> bool {
    (3..=16).contains(&username.len())
        && username
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
#[path = "../tests/unit/connection_store.rs"]
mod tests;
