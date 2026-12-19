use crate::{
    Error,
    bot::Context,
    location_store::{Dimension, Location},
};
use std::str::FromStr;

#[poise::command(
    slash_command,
    rename = "add-location",
    description_localized("en-US", "Save a Minecraft location")
)]
pub async fn add_location(
    ctx: Context<'_>,
    #[description = "A short name for this location"] name: String,
    #[description = "Required whole-number X coordinate"] x: i32,
    #[description = "Required whole-number Y coordinate"] y: i32,
    #[description = "Required whole-number Z coordinate"] z: i32,
    #[description = "overworld, nether, or end"] dimension: String,
) -> Result<(), Error> {
    ctx.defer_ephemeral().await?;

    let name = normalize_name(&name);
    if name.is_empty() {
        ctx.say("Please give the location a name.").await?;
        return Ok(());
    }

    let dimension = match Dimension::from_str(dimension.trim()) {
        Ok(dimension) => dimension,
        Err(()) => {
            ctx.say("Dimension must be `overworld`, `nether`, or `end`.")
                .await?;
            return Ok(());
        }
    };

    let location = Location {
        name,
        coordinates: [x, y, z],
        dimension,
    };

    match ctx.data().locations.add(location.clone()).await {
        Ok(true) => {
            ctx.say(format!(
                "Saved **{}** at X {}, Y {}, Z {} ({})",
                location.name,
                location.coordinates[0],
                location.coordinates[1],
                location.coordinates[2],
                location.dimension
            ))
            .await?;
        }
        Ok(false) => {
            ctx.say("A location with that name already exists.").await?;
        }
        Err(error) => {
            eprintln!("Failed to save location: {error}");
            ctx.say("I couldn't save that location. Please try again later.")
                .await?;
        }
    }

    Ok(())
}

fn normalize_name(name: &str) -> String {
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

#[poise::command(
    slash_command,
    description_localized("en-US", "Show saved Minecraft locations privately")
)]
pub async fn locations(ctx: Context<'_>) -> Result<(), Error> {
    ctx.defer_ephemeral().await?;

    let locations = ctx.data().locations.list().await;
    if locations.is_empty() {
        ctx.say("No locations have been added yet.").await?;
        return Ok(());
    }

    let message = locations
        .iter()
        .map(|location| {
            format!(
                "**{}** — X {}, Y {}, Z {} ({})",
                location.name,
                location.coordinates[0],
                location.coordinates[1],
                location.coordinates[2],
                location.dimension
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    ctx.say(message).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::normalize_name;

    #[test]
    fn location_names_are_trimmed_collapsed_and_title_cased() {
        assert_eq!(normalize_name("  main   BASE "), "Main Base");
        assert_eq!(normalize_name("   "), "");
    }
}
