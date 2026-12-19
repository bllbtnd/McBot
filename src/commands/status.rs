use crate::{
    Error,
    bot::{Context, check_bot_channel},
    trigger_app::{ApiReply, ServerStatus, format_status_message},
};
use poise::serenity_prelude::StatusCode;

#[poise::command(
    slash_command,
    description_localized("en-US", "Show live Minecraft server status")
)]
pub async fn status(ctx: Context<'_>) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let reply = match ctx.data().trigger_app.status().await {
        Ok(reply) => reply,
        Err(error) => {
            ctx.say(format!("Failed to reach trigger app: {error}"))
                .await?;
            return Ok(());
        }
    };

    ctx.say(status_reply_message(reply)).await?;
    Ok(())
}

fn status_reply_message(reply: ApiReply<ServerStatus>) -> String {
    match (reply.status, reply.data) {
        (StatusCode::OK, Some(status)) => format_status_message(&status),
        (StatusCode::UNAUTHORIZED, _) => {
            "Unauthorized: check TRIGGER_API_KEY / RESTART_PASSWORD.".to_string()
        }
        (status, _) => {
            format!("Trigger app returned {status}: {}", reply.message)
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/commands/status.rs"]
mod tests;
