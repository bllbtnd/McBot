use super::filter_by_dimension;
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
