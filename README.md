# McBot

A beginner-friendly Discord bot for checking and redeploying a Minecraft server through a trigger app.

## Project layout

- `src/main.rs` starts the program.
- `src/config.rs` reads and validates settings from environment variables.
- `src/bot.rs` connects to Discord and registers the slash commands.
- `src/commands/` contains one file for each Discord command.
- `src/trigger_app.rs` makes HTTP requests to the trigger app and formats server status.

## Configuration

Set these environment variables before starting the bot:

- `DISCORD_TOKEN`: the bot token from the Discord Developer Portal.
- `TRIGGER_APP_URL`: the base URL of the trigger app.
- `TRIGGER_API_KEY`: the API key used to authenticate with the trigger app.
- `GENERAL_CHANNEL_ID`: the Discord channel ID where redeploy notices are posted.
- `GUILD_ID` (optional): registers commands in one Discord server while testing. If omitted, commands are registered globally.

Keep tokens and API keys private. Do not commit them to the repository.
