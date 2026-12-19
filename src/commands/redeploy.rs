use crate::{
    Error,
    bot::{Context, check_bot_channel},
    trigger_app::{ApiReply, ServerStatus, format_status_message},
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

    let status_result = if reply.status == StatusCode::ACCEPTED {
        Some(
            data.trigger_app
                .status()
                .await
                .map_err(|error| error.to_string()),
        )
    } else {
        None
    };
    ctx.say(redeploy_reply_message(reply, status_result))
        .await?;
    Ok(())
}

fn redeploy_reply_message(
    reply: ApiReply<()>,
    status_result: Option<Result<ApiReply<ServerStatus>, String>>,
) -> String {
    match reply.status {
        StatusCode::ACCEPTED => {
            let status_note = match status_result {
                Some(Ok(ApiReply {
                    status: StatusCode::OK,
                    data: Some(status),
                    ..
                })) => format_status_message(&status),
                Some(Ok(reply)) => {
                    format!("Status check returned {}: {}", reply.status, reply.message)
                }
                Some(Err(error)) => format!("Status check failed: {error}"),
                None => "Status check was not performed.".to_string(),
            };

            format!("Redeploy queued: {}\n\n{status_note}", reply.message)
        }
        StatusCode::CONFLICT => format!("Skipped: {}", reply.message),
        StatusCode::UNAUTHORIZED => {
            "Unauthorized: check TRIGGER_API_KEY / RESTART_PASSWORD.".to_string()
        }
        _ => format!("Trigger app returned {}: {}", reply.status, reply.message),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/commands/redeploy.rs"]
mod tests;
