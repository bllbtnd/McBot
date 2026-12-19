use crate::{
    Error,
    bot::{Context, check_bot_channel},
    trigger_app::format_status_message,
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

    match (reply.status, reply.data) {
        (StatusCode::OK, Some(status)) => {
            ctx.say(format_status_message(&status)).await?;
        }
        (StatusCode::UNAUTHORIZED, _) => {
            ctx.say("Unauthorized: check TRIGGER_API_KEY / RESTART_PASSWORD.")
                .await?;
        }
        (status, _) => {
            ctx.say(format!("Trigger app returned {status}: {}", reply.message))
                .await?;
        }
    }

    Ok(())
}
