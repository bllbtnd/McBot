use crate::{
    Error, commands, config::Config, location_store::LocationStore, trigger_app::TriggerApp,
};
use poise::serenity_prelude as serenity;
use std::sync::Arc;

pub struct BotData {
    pub trigger_app: TriggerApp,
    pub bot_channel_id: serenity::ChannelId,
    pub locations: LocationStore,
}

pub type Context<'a> = poise::Context<'a, Arc<BotData>, Error>;

pub async fn check_bot_channel(ctx: &Context<'_>) -> Result<bool, Error> {
    ctx.defer_ephemeral().await?;

    let bot_channel_id = ctx.data().bot_channel_id;
    if ctx.channel_id() != bot_channel_id {
        ctx.say(format!("Please use <#{bot_channel_id}> for bot commands."))
            .await?;
        return Ok(false);
    }

    Ok(true)
}

pub async fn run(config: Config) -> Result<(), Error> {
    let locations = LocationStore::load("data/locations.json").await?;
    let bot_data = Arc::new(BotData {
        trigger_app: TriggerApp::new(config.trigger_app_url, config.trigger_api_key),
        bot_channel_id: serenity::ChannelId::new(config.bot_channel_id),
        locations,
    });

    let guild_id_override = config.guild_id;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![
                commands::status(),
                commands::redeploy(),
                commands::locations(),
                commands::add_location(),
            ],
            ..Default::default()
        })
        .setup(move |ctx, ready, framework| {
            let bot_data = Arc::clone(&bot_data);
            let guild_id = guild_id_override;
            let bot_name = ready.user.name.clone();

            Box::pin(async move {
                let registered_commands = &framework.options().commands;
                let registration = match guild_id {
                    Some(guild_id) => {
                        // Keep commands limited to the server when using GUILD_ID.
                        if let Err(error) =
                            serenity::Command::set_global_commands(&ctx.http, vec![]).await
                        {
                            eprintln!("Failed to clear global commands: {error}");
                        }

                        poise::builtins::register_in_guild(
                            ctx,
                            registered_commands,
                            serenity::GuildId::new(guild_id),
                        )
                        .await
                    }
                    None => poise::builtins::register_globally(ctx, registered_commands).await,
                };

                match registration {
                    Ok(_) => println!(
                        "Connected as {bot_name}; registered {} commands",
                        registered_commands.len()
                    ),
                    Err(error) => eprintln!("Command registration failed: {error}"),
                }

                Ok(bot_data)
            })
        })
        .build();

    let mut client = serenity::ClientBuilder::new(
        config.discord_token,
        serenity::GatewayIntents::non_privileged(),
    )
    .framework(framework)
    .await?;

    client.start().await?;
    Ok(())
}
