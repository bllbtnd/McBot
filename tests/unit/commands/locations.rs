use super::locations_embed;
use crate::location_store::{Dimension, Location};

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
