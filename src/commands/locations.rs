use crate::{
    Error,
    bot::{Context, check_bot_channel},
    location_store::{Dimension, Location, normalize_location_name},
};
use poise::{
    CreateReply,
    serenity_prelude::{Colour, builder::CreateEmbed, builder::CreateEmbedFooter},
};
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocationInputError {
    EmptyName,
    InvalidDimension,
}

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
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let location = match build_location(&name, [x, y, z], &dimension) {
        Ok(location) => location,
        Err(LocationInputError::EmptyName) => {
            ctx.say("Please give the location a name.").await?;
            return Ok(());
        }
        Err(LocationInputError::InvalidDimension) => {
            ctx.say("Dimension must be `overworld`, `nether`, or `end`.")
                .await?;
            return Ok(());
        }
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

#[poise::command(
    slash_command,
    description_localized("en-US", "Show saved Minecraft locations privately")
)]
pub async fn locations(
    ctx: Context<'_>,
    #[description = "Only show locations in this dimension"] dimension: Option<Dimension>,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let locations = filter_by_dimension(ctx.data().locations.list().await, dimension);
    let embed = locations_embed(locations, dimension);
    ctx.send(CreateReply::default().embed(embed).ephemeral(true))
        .await?;
    Ok(())
}

fn build_location(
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

fn locations_embed(locations: Vec<Location>, dimension: Option<Dimension>) -> CreateEmbed {
    let title = match dimension {
        Some(dimension) => format!("📍 {dimension} Locations"),
        None => "📍 Minecraft Locations".to_string(),
    };
    if locations.is_empty() {
        return CreateEmbed::new()
            .title(title)
            .description(match dimension {
                Some(dimension) => format!("No saved locations in **{dimension}**."),
                None => "No locations have been added yet.".to_string(),
            })
            .color(Colour::from_rgb(69, 130, 91))
            .footer(CreateEmbedFooter::new("Use /add-location to save a place."));
    }

    let mut embed = CreateEmbed::new()
        .title(title)
        .description(match dimension {
            Some(dimension) => format!("Your saved destinations in **{dimension}**:"),
            None => "Your saved destinations:".to_string(),
        })
        .color(Colour::from_rgb(69, 130, 91))
        .footer(CreateEmbedFooter::new(
            "Coordinates are X, Y, Z. Use /add-location to add another.",
        ));

    for location in locations {
        embed = embed.field(
            format!("{} · {}", location.name, location.dimension),
            format!(
                "**X** `{}`  ·  **Y** `{}`  ·  **Z** `{}`",
                location.coordinates[0], location.coordinates[1], location.coordinates[2]
            ),
            false,
        );
    }

    embed
}

fn filter_by_dimension(locations: Vec<Location>, dimension: Option<Dimension>) -> Vec<Location> {
    locations
        .into_iter()
        .filter(|location| dimension.is_none_or(|dimension| location.dimension == dimension))
        .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/commands/locations.rs"]
mod tests;
