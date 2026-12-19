# McBot

A beginner-friendly Discord bot for checking and redeploying a Minecraft server through a trigger app.

## Project layout

- `src/main.rs` starts the program.
- `src/config.rs` reads and validates settings from environment variables.
- `src/bot.rs` connects to Discord and registers the slash commands.
- `src/commands/` contains one file for each Discord command.
- `src/location_store.rs` loads and saves locations in a JSON file.
- `src/trigger_app.rs` makes HTTP requests to the trigger app and formats server status.

## Configuration

Set these environment variables before starting the bot:

- `DISCORD_TOKEN`: the bot token from the Discord Developer Portal.
- `TRIGGER_APP_URL`: the base URL of the trigger app.
- `TRIGGER_API_KEY`: the API key used to authenticate with the trigger app.
- `BOT_CHANNEL_ID`: the only Discord channel where the bot accepts slash commands.
- `BOT_INFO_MESSAGE_ID` (optional for first startup): the ID of the bot-authored message in `BOT_CHANNEL_ID` that contains the command guide.
- `GUILD_ID` (optional): registers commands in one Discord server while testing. If omitted, commands are registered globally.

Keep tokens and API keys private. Do not commit them to the repository.
The bot updates the command-guide message on startup with its restart time, online status, version, command scope, avatar, and current slash-command instructions. If `BOT_INFO_MESSAGE_ID` is not set, it creates a guide message and prints its ID in the startup log. Pin that message and set the ID as a secret for future updates. The bot can only edit messages authored by itself.

## Locations

Use slash commands in the channel configured by `BOT_CHANNEL_ID`. If a command is run elsewhere, the bot privately points the user to the configured channel. All command responses are private to the person who ran the command.

Use `/help` to privately view the full command guide. Use `/add-location` to save a location and `/locations` to view saved locations privately, optionally filtered by dimension.
All `/add-location` fields are required. Names are trimmed, repeated spaces are collapsed, and words are title-cased. Names are unique after normalization, so the same location cannot be added twice. Coordinates must be whole numbers and are always shown as X, Y, Z. The dimension must be `overworld`, `nether`, or `end`.
Locations are stored in `data/locations.json`. When running the Docker image, mount a persistent folder at `/app/data` (for example, `-v ./data:/app/data`) so the file survives container replacement.
