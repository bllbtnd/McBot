//! Persists active hotline threads and their cleanup state.

use crate::Error;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    io::{self, ErrorKind},
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Mutex;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct HotlineThreadRecord {
    pub thread_id: u64,
    pub starter_message_id: u64,
    pub owner_id: u64,
    pub deadline_unix_ms: Option<u64>,
    pub paused: bool,
    pub eyes_reactors: Vec<u64>,
    pub resolved: bool,
    #[serde(default)]
    pub notify_owner: bool,
    #[serde(default)]
    pub owner_notified: bool,
}

impl HotlineThreadRecord {
    pub fn new(thread_id: u64, starter_message_id: u64, owner_id: u64) -> Result<Self, Error> {
        Ok(Self {
            thread_id,
            starter_message_id,
            owner_id,
            deadline_unix_ms: Some(deadline_after(Duration::from_secs(24 * 60 * 60))?),
            paused: false,
            eyes_reactors: Vec::new(),
            resolved: false,
            notify_owner: false,
            owner_notified: false,
        })
    }

    pub fn remaining_time(&self) -> Result<Duration, Error> {
        let Some(deadline) = self.deadline_unix_ms else {
            return Ok(Duration::ZERO);
        };
        Ok(Duration::from_millis(
            deadline.saturating_sub(current_unix_ms()?),
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotlineReservation {
    Reserved,
    AlreadyOpen(u64),
    AlreadyOpening,
}

#[derive(Default)]
struct StoreState {
    records: BTreeMap<u64, HotlineThreadRecord>,
    pending_owners: HashSet<u64>,
}

pub struct HotlineStore {
    path: PathBuf,
    state: Mutex<StoreState>,
}

impl HotlineStore {
    pub async fn load(path: impl Into<PathBuf>) -> Result<Self, Error> {
        let path = path.into();
        let records: Vec<HotlineThreadRecord> = match tokio::fs::read_to_string(&path).await {
            Ok(contents) => serde_json::from_str(&contents)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.into()),
        };

        let mut stored_records = BTreeMap::new();
        let mut open_owners = HashSet::new();
        let mut starter_messages = HashSet::new();
        for record in records {
            validate_record(&record)?;
            if !starter_messages.insert(record.starter_message_id) {
                return Err(invalid_data("duplicate hotline starter message"));
            }
            if !record.resolved && !open_owners.insert(record.owner_id) {
                return Err(invalid_data("a user has multiple open hotline threads"));
            }
            if stored_records.insert(record.thread_id, record).is_some() {
                return Err(invalid_data("duplicate hotline thread"));
            }
        }

        Ok(Self {
            path,
            state: Mutex::new(StoreState {
                records: stored_records,
                pending_owners: HashSet::new(),
            }),
        })
    }

    pub async fn records(&self) -> Vec<HotlineThreadRecord> {
        self.state.lock().await.records.values().cloned().collect()
    }

    pub async fn reserve_owner(&self, owner_id: u64) -> HotlineReservation {
        let mut state = self.state.lock().await;
        if let Some(record) = state
            .records
            .values()
            .find(|record| record.owner_id == owner_id && !record.resolved)
        {
            return HotlineReservation::AlreadyOpen(record.thread_id);
        }
        if !state.pending_owners.insert(owner_id) {
            return HotlineReservation::AlreadyOpening;
        }
        HotlineReservation::Reserved
    }

    pub async fn release_owner(&self, owner_id: u64) {
        self.state.lock().await.pending_owners.remove(&owner_id);
    }

    pub async fn insert(&self, record: HotlineThreadRecord) -> Result<(), Error> {
        validate_record(&record)?;
        let mut state = self.state.lock().await;
        if !state.pending_owners.contains(&record.owner_id) {
            return Err(invalid_input(
                "hotline thread owner has no open reservation",
            ));
        }
        if state.records.contains_key(&record.thread_id)
            || state.records.values().any(|existing| {
                existing.starter_message_id == record.starter_message_id
                    || (existing.owner_id == record.owner_id && !existing.resolved)
            })
        {
            return Err(invalid_input("duplicate hotline thread or open owner"));
        }

        let mut updated_records = state.records.clone();
        updated_records.insert(record.thread_id, record.clone());
        self.save(&updated_records).await?;
        state.records = updated_records;
        state.pending_owners.remove(&record.owner_id);
        Ok(())
    }

    pub async fn reset_timer(&self, thread_id: u64) -> Result<bool, Error> {
        let mut state = self.state.lock().await;
        let Some(current) = state.records.get(&thread_id) else {
            return Ok(false);
        };
        if current.paused || current.resolved {
            return Ok(false);
        }

        let mut updated_records = state.records.clone();
        updated_records
            .get_mut(&thread_id)
            .expect("record was checked above")
            .deadline_unix_ms = Some(deadline_after(Duration::from_secs(24 * 60 * 60))?);
        self.save(&updated_records).await?;
        state.records = updated_records;
        Ok(true)
    }

    pub async fn add_eyes_reactor(&self, thread_id: u64, user_id: u64) -> Result<bool, Error> {
        let mut state = self.state.lock().await;
        let Some(current) = state.records.get(&thread_id) else {
            return Ok(false);
        };
        if current.resolved || current.eyes_reactors.contains(&user_id) {
            return Ok(false);
        }

        let mut updated_records = state.records.clone();
        let record = updated_records
            .get_mut(&thread_id)
            .expect("record was checked above");
        let should_pause = record.eyes_reactors.is_empty();
        record.eyes_reactors.push(user_id);
        if should_pause {
            record.paused = true;
            record.deadline_unix_ms = None;
        }
        self.save(&updated_records).await?;
        state.records = updated_records;
        Ok(should_pause)
    }

    pub async fn remove_eyes_reactor(&self, thread_id: u64, user_id: u64) -> Result<bool, Error> {
        let mut state = self.state.lock().await;
        let Some(current) = state.records.get(&thread_id) else {
            return Ok(false);
        };
        if !current.eyes_reactors.contains(&user_id) {
            return Ok(false);
        }

        let mut updated_records = state.records.clone();
        let record = updated_records
            .get_mut(&thread_id)
            .expect("record was checked above");
        record.eyes_reactors.retain(|reactor| *reactor != user_id);
        let should_resume = record.paused && record.eyes_reactors.is_empty();
        if should_resume {
            record.paused = false;
            record.deadline_unix_ms = Some(deadline_after(Duration::from_secs(24 * 60 * 60))?);
        }
        self.save(&updated_records).await?;
        state.records = updated_records;
        Ok(should_resume)
    }

    pub async fn mark_resolved(
        &self,
        thread_id: u64,
        retention: Duration,
        notify_owner: bool,
    ) -> Result<Option<HotlineThreadRecord>, Error> {
        let mut state = self.state.lock().await;
        let Some(current) = state.records.get(&thread_id) else {
            return Ok(None);
        };
        if current.resolved {
            return Ok(None);
        }

        let mut updated_records = state.records.clone();
        let record = updated_records
            .get_mut(&thread_id)
            .expect("record was checked above");
        record.resolved = true;
        record.paused = false;
        record.deadline_unix_ms = Some(deadline_after(retention)?);
        record.eyes_reactors.clear();
        record.notify_owner = notify_owner;
        record.owner_notified = false;
        let resolved_record = record.clone();
        self.save(&updated_records).await?;
        state.records = updated_records;
        Ok(Some(resolved_record))
    }

    pub async fn mark_owner_notified(&self, thread_id: u64) -> Result<bool, Error> {
        let mut state = self.state.lock().await;
        let Some(current) = state.records.get(&thread_id) else {
            return Ok(false);
        };
        if !current.resolved || !current.notify_owner || current.owner_notified {
            return Ok(false);
        }

        let mut updated_records = state.records.clone();
        updated_records
            .get_mut(&thread_id)
            .expect("record was checked above")
            .owner_notified = true;
        self.save(&updated_records).await?;
        state.records = updated_records;
        Ok(true)
    }

    pub async fn remove(&self, thread_id: u64) -> Result<bool, Error> {
        let mut state = self.state.lock().await;
        if !state.records.contains_key(&thread_id) {
            return Ok(false);
        }
        let mut updated_records = state.records.clone();
        updated_records.remove(&thread_id);
        self.save(&updated_records).await?;
        state.records = updated_records;
        Ok(true)
    }

    async fn save(&self, records: &BTreeMap<u64, HotlineThreadRecord>) -> Result<(), Error> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            tokio::fs::create_dir_all(parent).await?;
        }

        let serialized_records = records.values().collect::<Vec<_>>();
        let contents = serde_json::to_vec_pretty(&serialized_records)?;
        let temporary_path = self.path.with_extension("json.tmp");
        tokio::fs::write(&temporary_path, contents).await?;
        tokio::fs::rename(temporary_path, &self.path).await?;
        Ok(())
    }
}

fn validate_record(record: &HotlineThreadRecord) -> Result<(), Error> {
    if record.thread_id == 0 || record.starter_message_id == 0 || record.owner_id == 0 {
        return Err(invalid_data("hotline thread IDs must be non-zero"));
    }
    if record.resolved {
        if record.paused
            || !record.eyes_reactors.is_empty()
            || (record.owner_notified && !record.notify_owner)
        {
            return Err(invalid_data("resolved hotline threads cannot be paused"));
        }
    } else if record.paused {
        if record.deadline_unix_ms.is_some()
            || record.eyes_reactors.is_empty()
            || record.notify_owner
            || record.owner_notified
        {
            return Err(invalid_data(
                "paused hotline threads must have active eyes reactions",
            ));
        }
    } else if record.deadline_unix_ms.is_none()
        || !record.eyes_reactors.is_empty()
        || record.notify_owner
        || record.owner_notified
    {
        return Err(invalid_data(
            "active hotline threads must have an unpaused deadline",
        ));
    }

    Ok(())
}

fn current_unix_ms() -> Result<u64, Error> {
    let milliseconds = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    u64::try_from(milliseconds).map_err(|error| {
        io::Error::new(
            ErrorKind::InvalidData,
            format!("system time is out of range: {error}"),
        )
        .into()
    })
}

fn deadline_after(delay: Duration) -> Result<u64, Error> {
    let delay_ms = u64::try_from(delay.as_millis()).map_err(|error| {
        io::Error::new(
            ErrorKind::InvalidInput,
            format!("timer delay is too large: {error}"),
        )
    })?;
    current_unix_ms()?
        .checked_add(delay_ms)
        .ok_or_else(|| invalid_input("hotline timer deadline is out of range"))
}

fn invalid_data(message: &str) -> Error {
    io::Error::new(ErrorKind::InvalidData, message).into()
}

fn invalid_input(message: &str) -> Error {
    io::Error::new(ErrorKind::InvalidInput, message).into()
}

#[cfg(test)]
#[path = "../tests/unit/hotline_store.rs"]
mod tests;
