//! Shows the privately generated command guide.

use crate::{
    Error,
    bot::{CONNECT_REQUIREMENT_NOTICE, Context, check_bot_channel},
};
use poise::CreateReply;

#[poise::command(
    slash_command,
    description_localized("en-US", "Show the bot guide privately")
)]
pub async fn help(ctx: Context<'_>) -> Result<(), Error> {
    if !check_bot_channel(&ctx).await? {
        return Ok(());
    }

    let guide = ctx.data().command_guide.read().await.clone();
    match guide {
        Some(guide) => {
            ctx.send(
                CreateReply::default()
                    .content(CONNECT_REQUIREMENT_NOTICE)
                    .embed(guide)
                    .ephemeral(true),
            )
            .await?;
        }
        None => {
            ctx.say("The bot guide is not ready yet. Please try again shortly.")
                .await?;
        }
    }

    Ok(())
}
