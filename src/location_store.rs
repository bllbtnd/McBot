use crate::Error;
use serde::{Deserialize, Serialize};
use std::{fmt, io::ErrorKind, path::PathBuf, str::FromStr};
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

impl LocationStore {
    pub async fn load(path: impl Into<PathBuf>) -> Result<Self, Error> {
        let path = path.into();
        let locations = match tokio::fs::read_to_string(&path).await {
            Ok(contents) => serde_json::from_str(&contents)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };

        Ok(Self {
            path,
            locations: RwLock::new(locations),
        })
    }

    pub async fn list(&self) -> Vec<Location> {
        self.locations.read().await.clone()
    }

    pub async fn add(&self, location: Location) -> Result<bool, Error> {
        let mut current_locations = self.locations.write().await;
        if current_locations
            .iter()
            .any(|existing| existing.name.eq_ignore_ascii_case(&location.name))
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
mod tests {
    use super::{Dimension, Location, LocationStore};
    use std::{env, time::SystemTime};

    #[tokio::test]
    async fn locations_are_saved_and_loaded_again() {
        let unique_id = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "mcbot-locations-{}-{unique_id}.json",
            std::process::id()
        ));
        let location = Location {
            name: "Main base".to_string(),
            coordinates: [120, 64, -300],
            dimension: Dimension::Overworld,
        };

        let store = LocationStore::load(&path).await.unwrap();
        assert!(store.add(location.clone()).await.unwrap());
        assert!(!store.add(location.clone()).await.unwrap());

        let reloaded_store = LocationStore::load(&path).await.unwrap();
        assert_eq!(reloaded_store.list().await, vec![location]);

        tokio::fs::remove_file(path).await.unwrap();
    }
}
