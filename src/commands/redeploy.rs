use crate::{
    Error,
    bot::{Context, check_bot_channel},
    trigger_app::{ApiReply, format_status_message},
};
use poise::serenity_prelude::StatusCode;

#[poise::command(
    slash_command,
    description_localized("en-US", "Ask the trigger app to redeploy the Minecraft server")
)]
pub async fn redeploy(ctx: Context<'_>) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let data = ctx.data();
    let reply = match data.trigger_app.redeploy().await {
        Ok(reply) => reply,
        Err(error) => {
            ctx.say(format!("Failed to reach trigger app: {error}"))
                .await?;
            return Ok(());
        }
    };

    match reply.status {
        StatusCode::ACCEPTED => {
            let status_note = match data.trigger_app.status().await {
                Ok(ApiReply {
                    status: StatusCode::OK,
                    data: Some(status),
                    ..
                }) => format_status_message(&status),
                Ok(reply) => format!("Status check returned {}: {}", reply.status, reply.message),
                Err(error) => format!("Status check failed: {error}"),
            };

            ctx.say(format!(
                "Redeploy queued: {}\n\n{status_note}",
                reply.message
            ))
            .await?;
        }
        StatusCode::CONFLICT => {
            ctx.say(format!("Skipped: {}", reply.message)).await?;
        }
        StatusCode::UNAUTHORIZED => {
            ctx.say("Unauthorized: check TRIGGER_API_KEY / RESTART_PASSWORD.")
                .await?;
        }
        _ => {
            ctx.say(format!(
                "Trigger app returned {}: {}",
                reply.status, reply.message
            ))
            .await?;
        }
    }

    Ok(())
}
