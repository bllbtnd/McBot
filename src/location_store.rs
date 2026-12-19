use crate::Error;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fmt,
    io::{self, ErrorKind},
    path::PathBuf,
    str::FromStr,
};
use tokio::sync::RwLock;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Location {
    pub name: String,
    pub coordinates: [i32; 3],
    pub dimension: Dimension,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, poise::ChoiceParameter)]
#[serde(rename_all = "lowercase")]
pub enum Dimension {
    Overworld,
    Nether,
    End,
}

impl FromStr for Dimension {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "overworld" => Ok(Self::Overworld),
            "nether" => Ok(Self::Nether),
            "end" => Ok(Self::End),
            _ => Err(()),
        }
    }
}

impl fmt::Display for Dimension {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Overworld => "Overworld",
            Self::Nether => "Nether",
            Self::End => "End",
        };
        formatter.write_str(name)
    }
}

pub struct LocationStore {
    path: PathBuf,
    locations: RwLock<Vec<Location>>,
}

pub fn normalize_location_name(name: &str) -> String {
    name.split_whitespace()
        .map(|word| {
            let mut characters = word.chars();
            let Some(first_character) = characters.next() else {
                return String::new();
            };

            let mut normalized = first_character.to_uppercase().collect::<String>();
            normalized.push_str(&characters.as_str().to_lowercase());
            normalized
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl LocationStore {
    pub async fn load(path: impl Into<PathBuf>) -> Result<Self, Error> {
        let path = path.into();
        let mut locations: Vec<Location> = match tokio::fs::read_to_string(&path).await {
            Ok(contents) => serde_json::from_str(&contents)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };

        let mut unique_names = HashSet::with_capacity(locations.len());
        let mut names_were_normalized = false;
        for location in &mut locations {
            let normalized_name = normalize_location_name(&location.name);
            if normalized_name.is_empty() {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "a saved location has an empty name",
                )
                .into());
            }

            if !unique_names.insert(normalized_name.to_lowercase()) {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    format!("duplicate saved location name: {normalized_name}"),
                )
                .into());
            }

            names_were_normalized |= location.name != normalized_name;
            location.name = normalized_name;
        }

        let store = Self {
            path,
            locations: RwLock::new(locations),
        };

        if names_were_normalized {
            let locations = store.list().await;
            store.save(&locations).await?;
        }

        Ok(store)
    }

    pub async fn list(&self) -> Vec<Location> {
        self.locations.read().await.clone()
    }

    pub async fn add(&self, location: Location) -> Result<bool, Error> {
        let mut current_locations = self.locations.write().await;
        let mut location = location;
        location.name = normalize_location_name(&location.name);
        if location.name.is_empty() {
            return Err(io::Error::new(ErrorKind::InvalidInput, "location name is empty").into());
        }

        let name_key = location.name.to_lowercase();
        if current_locations
            .iter()
            .any(|existing| existing.name.to_lowercase() == name_key)
        {
            return Ok(false);
        }

        let mut updated_locations = current_locations.clone();
        updated_locations.push(location);
        self.save(&updated_locations).await?;
        *current_locations = updated_locations;

        Ok(true)
    }

    async fn save(&self, locations: &[Location]) -> Result<(), Error> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            tokio::fs::create_dir_all(parent).await?;
        }

        let contents = serde_json::to_vec_pretty(locations)?;
        let temporary_path = self.path.with_extension("json.tmp");
        tokio::fs::write(&temporary_path, contents).await?;
        tokio::fs::rename(temporary_path, &self.path).await?;

        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/location_store.rs"]
mod tests;
