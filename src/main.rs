use poise::serenity_prelude as serenity;
use reqwest::StatusCode;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatusResponse {
    online: bool,
    latency_ms: Option<u64>,
    players: Vec<String>,
}

struct BotData {
    http: reqwest::Client,
    trigger_url: String,
    api_key: String,
    general_channel_id: serenity::ChannelId,
}

type Error = Box<dyn std::error::Error + Send + Sync>;
type Context<'a> = poise::Context<'a, Arc<BotData>, Error>;

fn format_status_message(st: &StatusResponse) -> String {
    if !st.online {
        return "Server is **offline**.".to_string();
    }

    let ping_text = st
        .latency_ms
        .map(|ms| format!("{ms}ms"))
        .unwrap_or_else(|| "n/a".to_string());
    let players_text = if st.players.is_empty() {
        "none".to_string()
    } else {
        st.players.join(", ")
    };

    format!(
        "Server is **online** ({ping_text}) - Players ({}): {players_text}",
        st.players.len()
    )
}

async fn fetch_status(
    data: &BotData,
) -> Result<(StatusCode, Option<StatusResponse>, String), Error> {
    let endpoint = format!("{}/api/status", data.trigger_url.trim_end_matches('/'));
    let response = data
        .http
        .get(&endpoint)
        .bearer_auth(&data.api_key)
        .send()
        .await?;

    let code = response.status();
    let body: serde_json::Value = response.json().await.unwrap_or_default();
    let message = body["message"]
        .as_str()
        .unwrap_or("No message returned by trigger app.")
        .to_string();

    if code == StatusCode::OK {
        let parsed: StatusResponse = serde_json::from_value(body)?;
        return Ok((code, Some(parsed), message));
    }

    Ok((code, None, message))
}

#[poise::command(
    slash_command,
    description_localized("en-US", "Show live Minecraft server status")
)]
async fn status(ctx: Context<'_>) -> Result<(), Error> {
    ctx.defer().await?;

    let data = ctx.data();
    let (code, parsed, message) = match fetch_status(data).await {
        Ok(res) => res,
        Err(err) => {
            ctx.say(format!("Failed to reach trigger app: {err}")).await?;
            return Ok(());
        }
    };

    match (code, parsed) {
        (StatusCode::OK, Some(st)) => {
            ctx.say(format_status_message(&st)).await?;
        }
        (StatusCode::UNAUTHORIZED, _) => {
            ctx.say("Unauthorized: check TRIGGER_API_KEY / RESTART_PASSWORD.")
                .await?;
        }
        _ => {
            ctx.say(format!("Trigger app returned {code}: {message}"))
                .await?;
        }
    }

    Ok(())
}

#[poise::command(
    slash_command,
    description_localized("en-US", "Ask the trigger app to redeploy the Minecraft server")
)]
async fn redeploy(ctx: Context<'_>) -> Result<(), Error> {
    ctx.defer().await?;

    let data = ctx.data();
    let endpoint = format!("{}/api/redeploy", data.trigger_url.trim_end_matches('/'));

    let response = data
        .http
        .post(&endpoint)
        .bearer_auth(&data.api_key)
        .send()
        .await;

    let response = match response {
        Ok(res) => res,
        Err(err) => {
            ctx.say(format!("Failed to reach trigger app: {err}")).await?;
            return Ok(());
        }
    };

    let code = response.status();
    let body: serde_json::Value = response.json().await.unwrap_or_default();
    let message = body["message"]
        .as_str()
        .unwrap_or("No message returned by trigger app.");

    match code {
        StatusCode::ACCEPTED => {
            ctx.say(format!("Redeploy queued: {message}")).await?;

            let status_note = match fetch_status(data).await {
                Ok((StatusCode::OK, Some(st), _)) => format_status_message(&st),
                Ok((err_code, _, err_msg)) => {
                    format!("Status check returned {err_code}: {err_msg}")
                }
                Err(err) => format!("Status check failed: {err}"),
            };

            let _ = data
                .general_channel_id
                .say(
                    ctx.serenity_context(),
                    format!("Redeploy triggered - {status_note}"),
                )
                .await;
        }
        StatusCode::CONFLICT => {
            ctx.say(format!("Skipped: {message}")).await?;
        }
        StatusCode::UNAUTHORIZED => {
            ctx.say("Unauthorized: check TRIGGER_API_KEY / RESTART_PASSWORD.")
                .await?;
        }
        _ => {
            ctx.say(format!("Trigger app returned {code}: {message}"))
                .await?;
        }
    }

    Ok(())
}

fn read_env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("missing {name}"))
}

#[tokio::main]
async fn main() {
    let discord_token = read_env("DISCORD_TOKEN");
    let trigger_url = read_env("TRIGGER_APP_URL");
    let api_key = read_env("TRIGGER_API_KEY");
    let general_channel_id: u64 = read_env("GENERAL_CHANNEL_ID")
        .parse()
        .expect("GENERAL_CHANNEL_ID must be a valid u64");
    let guild_id_override: Option<u64> = std::env::var("GUILD_ID")
        .ok()
        .and_then(|v| v.parse().ok());

    let bot_data = Arc::new(BotData {
        http: reqwest::Client::new(),
        trigger_url,
        api_key,
        general_channel_id: serenity::ChannelId::new(general_channel_id),
    });

    let intents = serenity::GatewayIntents::non_privileged();

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![status(), redeploy()],
            ..Default::default()
        })
        .setup(move |ctx, ready, framework| {
            let data_for_setup = Arc::clone(&bot_data);
            let guild_id = guild_id_override;
            let bot_name = ready.user.name.clone();
            Box::pin(async move {
                let cmds = &framework.options().commands;
                let reg_result = match guild_id {
                    Some(gid) => {
                        if let Err(err) =
                            serenity::Command::set_global_commands(&ctx.http, vec![]).await
                        {
                            eprintln!("Failed to clear global commands: {err}");
                        }
                        poise::builtins::register_in_guild(
                            ctx,
                            cmds,
                            serenity::GuildId::new(gid),
                        )
                            .await
                    }
                    None => poise::builtins::register_globally(ctx, cmds).await,
                };

                match reg_result {
                    Ok(_) => {
                        println!("Connected as {bot_name}; registered {} commands", cmds.len())
                    }
                    Err(err) => eprintln!("Command registration failed: {err}"),
                }

                Ok(data_for_setup)
            })
        })
        .build();

    let mut client = serenity::ClientBuilder::new(discord_token, intents)
        .framework(framework)
        .await
        .expect("failed to create client");

    client.start().await.expect("client error");
}