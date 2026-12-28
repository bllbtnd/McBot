//! Lets Discord administrators undo a saved Minecraft connection.

use crate::{
    Error,
    bot::{Context, MEMBER_ROLE_ID, check_bot_channel_only, has_admin_permission},
};
use poise::serenity_prelude::{self as serenity, RoleId, UserId};

#[poise::command(
    slash_command,
    description_localized(
        "en-US",
        "Admin only: remove a Minecraft connection by its saved Discord username"
    )
)]
pub async fn disconnect(
    ctx: Context<'_>,
    #[description = "Discord username saved by /connect, not a server nickname"]
    discord_username: String,
) -> Result<(), Error> {
    if !check_bot_channel_only(&ctx).await? {
        return Ok(());
    }

    let Some(admin) = ctx.author_member().await else {
        ctx.say("This command is only available in the Discord server.")
            .await?;
        return Ok(());
    };
    if !admin.permissions.is_some_and(has_admin_permission) {
        ctx.say("Only Discord administrators can use `/disconnect`.")
            .await?;
        return Ok(());
    }

    let discord_username = discord_username.trim();
    if discord_username.is_empty() {
        ctx.say("Enter the Discord username saved by `/connect`.")
            .await?;
        return Ok(());
    }

    let data = ctx.data();
    let _connection_guard = data.connection_lock.lock().await;
    let matches = data
        .connections
        .find_by_discord_username(discord_username)
        .await;
    let connection = match matches.as_slice() {
        [] => {
            ctx.say(format!(
                "No saved Minecraft connection was found for `{discord_username}`."
            ))
            .await?;
            return Ok(());
        }
        [connection] => connection.clone(),
        _ => {
            ctx.say("That saved Discord username matches more than one connection, so nothing was changed.")
                .await?;
            return Ok(());
        }
    };

    let whitelist_reply = data
        .trigger_app
        .remove_from_whitelist(&connection.minecraft_username)
        .await?;
    if !whitelist_reply.status.is_success() {
        eprintln!(
            "Minecraft whitelist removal failed with {}: {}",
            whitelist_reply.status, whitelist_reply.message
        );
        ctx.say("Minecraft did not confirm whitelist removal; the member role and saved connection were left unchanged.")
            .await?;
        return Ok(());
    }

    let Some(guild_id) = ctx.guild_id() else {
        ctx.say("Minecraft whitelist removed, but the Discord server could not be identified. The connection record was kept.")
            .await?;
        return Ok(());
    };
    if let Err(error) = remove_member_role(
        ctx.http(),
        guild_id,
        UserId::new(connection.discord_user_id),
        RoleId::new(MEMBER_ROLE_ID),
    )
    .await
    {
        eprintln!("Minecraft whitelist removed, but failed to remove Discord member role: {error}");
        ctx.say("Minecraft whitelist removed, but the Discord member role could not be removed. The saved connection was kept; retry `/disconnect` after fixing the Discord permission issue.")
            .await?;
        return Ok(());
    }

    let removed = match data.connections.remove(connection.discord_user_id).await {
        Ok(removed) => removed,
        Err(error) => {
            eprintln!(
                "Minecraft whitelist and member role were removed, but the saved connection could not be deleted: {error}"
            );
            ctx.say("The Minecraft whitelist entry and Discord role were removed, but the saved connection could not be deleted. Retry `/disconnect` after resolving the storage issue.")
                .await?;
            return Ok(());
        }
    };
    if removed.is_none() {
        ctx.say("The Minecraft whitelist and Discord role were removed, but the saved connection was already missing.")
            .await?;
        return Ok(());
    }

    ctx.say(format!(
        "Disconnected `{}` from **{}**: removed the Minecraft whitelist entry, member role, and saved connection.",
        connection.discord_username, connection.minecraft_username
    ))
    .await?;
    Ok(())
}

async fn remove_member_role(
    http: &serenity::Http,
    guild_id: serenity::GuildId,
    user_id: UserId,
    role_id: RoleId,
) -> Result<(), serenity::Error> {
    let member = match guild_id.member(http, user_id).await {
        Ok(member) => member,
        Err(error) if is_member_not_found(&error) => return Ok(()),
        Err(error) => return Err(error),
    };

    if member.roles.contains(&role_id)
        && let Err(error) = member.remove_role(http, role_id).await
        && !is_member_not_found(&error)
    {
        return Err(error);
    }

    Ok(())
}

fn is_member_not_found(error: &serenity::Error) -> bool {
    matches!(
        error,
        serenity::Error::Http(http_error)
            if http_error.status_code().is_some_and(|status| status.as_u16() == 404)
    )
}
