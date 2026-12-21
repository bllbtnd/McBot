use super::{LocationInputError, build_location, filter_by_dimension};
use crate::location_store::{Dimension, Location};

#[test]
fn filtering_returns_only_locations_in_the_selected_dimension() {
    let overworld_location = Location {
        name: "Main Base".to_string(),
        coordinates: [0, 64, 0],
        dimension: Dimension::Overworld,
    };
    let nether_location = Location {
        name: "Nether Hub".to_string(),
        coordinates: [10, 70, 10],
        dimension: Dimension::Nether,
    };

    assert_eq!(
        filter_by_dimension(
            vec![overworld_location, nether_location.clone()],
            Some(Dimension::Nether)
        ),
        vec![nether_location]
    );
}

#[test]
fn filtering_without_a_dimension_keeps_every_location() {
    let locations = vec![
        Location {
            name: "Main Base".to_string(),
            coordinates: [0, 64, 0],
            dimension: Dimension::Overworld,
        },
        Location {
            name: "Nether Hub".to_string(),
            coordinates: [10, 70, 10],
            dimension: Dimension::Nether,
        },
    ];

    assert_eq!(filter_by_dimension(locations.clone(), None), locations);
}

#[test]
fn location_input_is_normalized_and_validated() {
    let location = build_location("  nether   HUB ", [1, 2, 3], " NETHER ").unwrap();
    assert_eq!(location.name, "Nether Hub");
    assert_eq!(location.coordinates, [1, 2, 3]);
    assert_eq!(location.dimension, Dimension::Nether);

    assert_eq!(
        build_location(" \n ", [0, 0, 0], "overworld"),
        Err(LocationInputError::EmptyName)
    );
    assert_eq!(
        build_location("Base", [0, 0, 0], "the moon"),
        Err(LocationInputError::InvalidDimension)
    );
}
