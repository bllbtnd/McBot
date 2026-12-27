//! Validates, creates, and filters saved Minecraft locations.

use crate::{
    location_store::{Dimension, EditLocationResult, Location, LocationStore},
    tools::text::normalize_location_name,
};
use std::str::FromStr;

pub enum AddLocationError {
    InvalidInput(LocationInputError),
    Storage(crate::Error),
}

pub enum AddLocationResult {
    Added(Location),
    AlreadyExists,
}

pub enum EditLocationError {
    InvalidInput(LocationInputError),
    Storage(crate::Error),
}

pub enum DeleteLocationError {
    Storage(crate::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocationInputError {
    EmptyName,
    InvalidDimension,
}

pub fn build_location(
    name: &str,
    coordinates: [i32; 3],
    dimension: &str,
) -> Result<Location, LocationInputError> {
    let name = normalize_location_name(name);
    if name.is_empty() {
        return Err(LocationInputError::EmptyName);
    }

    let dimension =
        Dimension::from_str(dimension.trim()).map_err(|()| LocationInputError::InvalidDimension)?;

    Ok(Location {
        name,
        coordinates,
        dimension,
    })
}

pub async fn save_location(
    store: &LocationStore,
    name: &str,
    coordinates: [i32; 3],
    dimension: &str,
) -> Result<AddLocationResult, AddLocationError> {
    let location =
        build_location(name, coordinates, dimension).map_err(AddLocationError::InvalidInput)?;

    match store.add(location.clone()).await {
        Ok(true) => Ok(AddLocationResult::Added(location)),
        Ok(false) => Ok(AddLocationResult::AlreadyExists),
        Err(error) => Err(AddLocationError::Storage(error)),
    }
}

pub async fn edit_location(
    store: &LocationStore,
    existing_name: &str,
    name: &str,
    coordinates: [i32; 3],
    dimension: &str,
) -> Result<EditLocationResult, EditLocationError> {
    let location =
        build_location(name, coordinates, dimension).map_err(EditLocationError::InvalidInput)?;
    store
        .edit(existing_name, location)
        .await
        .map_err(EditLocationError::Storage)
}

pub async fn delete_location(
    store: &LocationStore,
    name: &str,
) -> Result<bool, DeleteLocationError> {
    store
        .delete(name)
        .await
        .map_err(DeleteLocationError::Storage)
}

pub fn filter_by_dimension(
    locations: Vec<Location>,
    selected_dimension: Option<Dimension>,
) -> Vec<Location> {
    locations
        .into_iter()
        .filter(|location| match selected_dimension {
            Some(dimension) => location.dimension == dimension,
            None => true,
        })
        .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/services/locations.rs"]
mod tests;
