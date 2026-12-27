//! Defines saved Minecraft locations and persists them as JSON.

use crate::{Error, tools::text::normalize_location_name};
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

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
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

pub enum EditLocationResult {
    Updated,
    NotFound,
    NameAlreadyExists,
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

        // Loading also upgrades older files by rewriting names in their normalized form.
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

        // Save before updating memory so a failed write leaves the current list unchanged.
        self.save(&updated_locations).await?;
        *current_locations = updated_locations;

        Ok(true)
    }

    pub async fn edit(
        &self,
        existing_name: &str,
        mut location: Location,
    ) -> Result<EditLocationResult, Error> {
        let mut current_locations = self.locations.write().await;
        let existing_name = normalize_location_name(existing_name).to_lowercase();
        let Some(existing_index) = current_locations
            .iter()
            .position(|existing| existing.name.to_lowercase() == existing_name)
        else {
            return Ok(EditLocationResult::NotFound);
        };

        location.name = normalize_location_name(&location.name);
        if location.name.is_empty() {
            return Err(io::Error::new(ErrorKind::InvalidInput, "location name is empty").into());
        }
        let name_key = location.name.to_lowercase();
        if current_locations
            .iter()
            .enumerate()
            .any(|(index, existing)| {
                index != existing_index && existing.name.to_lowercase() == name_key
            })
        {
            return Ok(EditLocationResult::NameAlreadyExists);
        }

        let mut updated_locations = current_locations.clone();
        updated_locations[existing_index] = location;
        self.save(&updated_locations).await?;
        *current_locations = updated_locations;

        Ok(EditLocationResult::Updated)
    }

    pub async fn delete(&self, name: &str) -> Result<bool, Error> {
        let mut current_locations = self.locations.write().await;
        let name = normalize_location_name(name).to_lowercase();
        let Some(index) = current_locations
            .iter()
            .position(|location| location.name.to_lowercase() == name)
        else {
            return Ok(false);
        };

        let mut updated_locations = current_locations.clone();
        updated_locations.remove(index);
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
        // Write to a temporary file before replacing the saved JSON.
        tokio::fs::write(&temporary_path, contents).await?;
        tokio::fs::rename(temporary_path, &self.path).await?;

        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/location_store.rs"]
mod tests;
