//! Adds saved Minecraft locations and displays them by dimension.

use crate::{
    Error,
    bot::{Context, check_bot_channel},
    location_store::{Dimension, EditLocationResult, Location},
    services::locations::{
        AddLocationError, AddLocationResult, DeleteLocationError, EditLocationError,
        LocationInputError, delete_location, edit_location, filter_by_dimension, save_location,
    },
};
use poise::{
    CreateReply,
    serenity_prelude::{Colour, builder::CreateEmbed, builder::CreateEmbedFooter},
};

#[derive(Clone, Copy, Debug, poise::ChoiceParameter)]
enum DimensionChoice {
    Overworld,
    Nether,
    End,
}

impl From<DimensionChoice> for Dimension {
    fn from(choice: DimensionChoice) -> Self {
        match choice {
            DimensionChoice::Overworld => Self::Overworld,
            DimensionChoice::Nether => Self::Nether,
            DimensionChoice::End => Self::End,
        }
    }
}

#[poise::command(
    slash_command,
    rename = "location-add",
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

    match save_location(&ctx.data().locations, &name, [x, y, z], &dimension).await {
        Ok(AddLocationResult::Added(location)) => {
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
        Ok(AddLocationResult::AlreadyExists) => {
            ctx.say("A location with that name already exists.").await?;
        }
        Err(AddLocationError::InvalidInput(LocationInputError::EmptyName)) => {
            ctx.say("Please give the location a name.").await?;
        }
        Err(AddLocationError::InvalidInput(LocationInputError::InvalidDimension)) => {
            ctx.say("Dimension must be `overworld`, `nether`, or `end`.")
                .await?;
        }
        Err(AddLocationError::Storage(error)) => {
            eprintln!("Failed to save location: {error}");
            ctx.say("I couldn't save that location. Please try again later.")
                .await?;
        }
    }

    Ok(())
}

#[poise::command(
    slash_command,
    rename = "location-edit",
    description_localized("en-US", "Edit a saved Minecraft location")
)]
pub async fn location_edit(
    ctx: Context<'_>,
    #[description = "The current name of the location"] existing_name: String,
    #[description = "The updated name for this location"] name: String,
    #[description = "Required whole-number X coordinate"] x: i32,
    #[description = "Required whole-number Y coordinate"] y: i32,
    #[description = "Required whole-number Z coordinate"] z: i32,
    #[description = "overworld, nether, or end"] dimension: String,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    match edit_location(
        &ctx.data().locations,
        &existing_name,
        &name,
        [x, y, z],
        &dimension,
    )
    .await
    {
        Ok(EditLocationResult::Updated) => {
            ctx.say(format!("Updated **{}**.", name.trim())).await?;
        }
        Ok(EditLocationResult::NotFound) => {
            ctx.say("I couldn't find a location with that name.")
                .await?;
        }
        Ok(EditLocationResult::NameAlreadyExists) => {
            ctx.say("Another location already uses that name.").await?;
        }
        Err(EditLocationError::InvalidInput(LocationInputError::EmptyName)) => {
            ctx.say("Please give the location a name.").await?;
        }
        Err(EditLocationError::InvalidInput(LocationInputError::InvalidDimension)) => {
            ctx.say("Dimension must be `overworld`, `nether`, or `end`.")
                .await?;
        }
        Err(EditLocationError::Storage(error)) => {
            eprintln!("Failed to edit location: {error}");
            ctx.say("I couldn't edit that location. Please try again later.")
                .await?;
        }
    }

    Ok(())
}

#[poise::command(
    slash_command,
    rename = "location-delete",
    description_localized("en-US", "Delete a saved Minecraft location")
)]
pub async fn location_delete(
    ctx: Context<'_>,
    #[description = "The name of the location to delete"] name: String,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    match delete_location(&ctx.data().locations, &name).await {
        Ok(true) => {
            ctx.say(format!("Deleted **{}**.", name.trim())).await?;
        }
        Ok(false) => {
            ctx.say("I couldn't find a location with that name.")
                .await?;
        }
        Err(DeleteLocationError::Storage(error)) => {
            eprintln!("Failed to delete location: {error}");
            ctx.say("I couldn't delete that location. Please try again later.")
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
    #[description = "Only show locations in this dimension"] dimension: Option<DimensionChoice>,
) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let dimension = dimension.map(Dimension::from);
    let locations = filter_by_dimension(ctx.data().locations.list().await, dimension);
    let embed = locations_embed(locations, dimension);
    ctx.send(CreateReply::default().embed(embed).ephemeral(true))
        .await?;
    Ok(())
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
            .footer(CreateEmbedFooter::new("Use /location-add to save a place."));
    }

    let mut embed = CreateEmbed::new()
        .title(title)
        .description(match dimension {
            Some(dimension) => format!("Your saved destinations in **{dimension}**:"),
            None => "Your saved destinations:".to_string(),
        })
        .color(Colour::from_rgb(69, 130, 91))
        .footer(CreateEmbedFooter::new(
            "Coordinates are X, Y, Z. Use /location-add to add another.",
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

#[cfg(test)]
#[path = "../../tests/unit/commands/locations.rs"]
mod tests;
