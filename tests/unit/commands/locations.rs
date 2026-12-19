use super::{LocationInputError, build_location, filter_by_dimension, locations_embed};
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

#[test]
fn empty_location_embeds_explain_how_to_add_a_location() {
    let all_dimensions = serde_json::to_value(locations_embed(vec![], None)).unwrap();
    assert_eq!(
        all_dimensions["description"],
        "No locations have been added yet."
    );

    let one_dimension =
        serde_json::to_value(locations_embed(vec![], Some(Dimension::End))).unwrap();
    assert_eq!(
        one_dimension["description"],
        "No saved locations in **End**."
    );
}

#[test]
fn populated_location_embed_shows_coordinates_and_dimensions() {
    let location = Location {
        name: "Main Base".to_string(),
        coordinates: [-12, 64, 300],
        dimension: Dimension::Overworld,
    };
    let embed = serde_json::to_value(locations_embed(vec![location], None)).unwrap();

    assert_eq!(embed["fields"][0]["name"], "Main Base · Overworld");
    assert!(
        embed["fields"][0]["value"]
            .as_str()
            .unwrap()
            .contains("`-12`")
    );
    assert!(
        embed["fields"][0]["value"]
            .as_str()
            .unwrap()
            .contains("`300`")
    );
}
