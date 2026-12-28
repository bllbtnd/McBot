//! Connects a Discord account to Minecraft and grants the member role.

use crate::{
    Error,
    bot::{Context, MEMBER_ROLE_ID, check_bot_channel_only},
    connection_store::{ConnectionResult, valid_minecraft_username},
};
use poise::serenity_prelude::{RoleId, builder::CreateEmbed};

#[poise::command(
    slash_command,
    description_localized(
        "en-US",
        "Whitelist your Minecraft account and get the member role; the server must be running"
    )
)]
pub async fn connect(
    ctx: Context<'_>,
    #[description = "Your Minecraft Java username"] minecraft_username: String,
) -> Result<(), Error> {
    if !check_bot_channel_only(&ctx).await? {
        return Ok(());
    }

    let Some(member) = ctx.author_member().await else {
        ctx.say("Use `/connect` in the Discord server, not in a direct message.")
            .await?;
        return Ok(());
    };

    let member_role = RoleId::new(MEMBER_ROLE_ID);
    if member.roles.contains(&member_role) {
        ctx.say("You already have the member role.").await?;
        return Ok(());
    }

    if !valid_minecraft_username(&minecraft_username) {
        ctx.say("Enter a Minecraft username that is 3–16 characters long and contains only letters, numbers, or underscores.")
            .await?;
        return Ok(());
    }

    let data = ctx.data();
    let _connection_guard = data.connection_lock.lock().await;
    let user_id = ctx.author().id.get();
    match data
        .connections
        .can_link(user_id, &minecraft_username)
        .await
    {
        ConnectionResult::DiscordAlreadyConnected => {
            ctx.say("Your Discord account is already connected to a different Minecraft username. Connections cannot be changed here.")
                .await?;
            return Ok(());
        }
        ConnectionResult::MinecraftAlreadyConnected => {
            ctx.say("That Minecraft username is already connected to another Discord account.")
                .await?;
            return Ok(());
        }
        ConnectionResult::Connected | ConnectionResult::AlreadyConnected => {}
    }

    let whitelist_reply = data.trigger_app.whitelist(&minecraft_username).await?;
    if !whitelist_reply.status.is_success() {
        eprintln!(
            "Minecraft whitelist request failed with {}: {}",
            whitelist_reply.status, whitelist_reply.message
        );
        ctx.send(
            poise::CreateReply::default().ephemeral(true).embed(
                CreateEmbed::new()
                    .title("Minecraft whitelist failed")
                    .description(
                        "Whitelisting only works while Minecraft is running. Start it with `/start`, then try `/connect` again.",
                    ),
            ),
        )
        .await?;
        return Ok(());
    }

    let link_result = data
        .connections
        .link(user_id, &ctx.author().name, &minecraft_username)
        .await?;
    let confirmation = match link_result {
        ConnectionResult::Connected => {
            format!("Whitelisted **{minecraft_username}** and gave you the member role.")
        }
        ConnectionResult::AlreadyConnected => format!(
            "**{minecraft_username}** is whitelisted and your member role has been restored."
        ),
        ConnectionResult::DiscordAlreadyConnected | ConnectionResult::MinecraftAlreadyConnected => {
            ctx.say("This account could not be connected because it is already linked.")
                .await?;
            return Ok(());
        }
    };
    member.add_role(ctx.http(), member_role).await?;
    ctx.say(confirmation).await?;
    Ok(())
}
