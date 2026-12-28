# McBot

A beginner-friendly Discord bot for checking and starting a Minecraft server through a trigger app.

## Project layout

- `src/main.rs` starts the program.
- `src/config.rs` reads and validates settings from environment variables.
- `src/bot.rs` connects to Discord and registers the slash commands.
- `src/connection_store.rs` saves Discord-to-Minecraft account connections.
- `src/commands/` contains one file for each Discord command.
- `src/location_store.rs` loads and saves locations in a JSON file.
- `src/player_stats.rs` saves the latest player totals, and `src/stats_server.rs` receives them from the Minecraft server.
- `scripts/minecraft-stats-sync.sh` runs next to the Minecraft server and sends player totals to the bot.
- `src/trigger_app.rs` makes HTTP requests to the trigger app and formats server status.
- Unit tests live under `tests/unit/`, grouped by the module they cover. Run them with `cargo test`. Two tests of the stats script also need bash, curl and jq; include them with `cargo test -- --include-ignored`.
- To view a local coverage report, install the tools with `rustup component add llvm-tools-preview` and `cargo install cargo-llvm-cov --locked`, then run `cargo llvm-cov --all-targets --html`. Rust CI requires at least 50% line coverage.

The Docker build runs all tests before compiling the release binary. If a test fails, the image build stops and deployment cannot proceed. On Railway, select the Dockerfile builder so deployment uses this test gate.

The GitHub Actions Rust workflow runs formatting, Clippy, build, tests, a 50% minimum line-coverage check, and dependency security audits for pushes and pull requests on every branch. Each pull request must increase the package version in `Cargo.toml` compared with its base branch; a patch, minor, or major bump passes. Commit the matching `Cargo.lock` update as well. CI commands and read-only status requests retry three times; the server-start request is sent only once to avoid duplicate starts. The Docker workflow runs for pull requests and every push to `master`, regardless of who pushes. The nightly workflow runs those Rust and Docker checks, then tests the Minecraft server lifecycle through the trigger app: it waits for an online server to become idle and shut down, requests a start, verifies startup within one minute, and verifies idle shutdown after 600 seconds with no players (allowing 30 seconds for polling and shutdown). Add `TRIGGER_APP_URL` and `TRIGGER_API_KEY` as repository Actions secrets for this test. CI notifications use the `DISCORD_WEBHOOK_URL` repository secret, while pull request notifications use the separate `DISCORD_DEV_WEBHOOK_URL` secret. PR notifications include the title, description, opener, branches, review summaries, inline review comments, PR discussion comments, a link to the PR, and the latest review state per reviewer on merge. Add both webhook URLs under **Settings → Secrets and variables → Actions**. The notification workflows use event and review metadata only; they do not check out or execute pull-request code.

## Configuration

Set these environment variables before starting the bot:

- `DISCORD_TOKEN`: the bot token from the Discord Developer Portal.
- `TRIGGER_APP_URL`: the base URL of the trigger app.
- `TRIGGER_API_KEY`: the API key used to authenticate with the trigger app.
- `BOT_CHANNEL_ID`: the only Discord channel where the bot accepts slash commands.
- `ANNOUNCEMENTS_CHANNEL_ID`: the Discord channel where `/announce` posts every announcement.
- `HOTLINE_CHANNEL_ID`: the text channel where each human post starts a hotline thread.
- `BOT_INFO_MESSAGE_ID` (optional for first startup): the ID of the bot-authored message in `BOT_CHANNEL_ID` that contains the command guide.
- `GUILD_ID` (optional): registers commands in one Discord server while testing. If omitted, commands are registered globally.
- `STATS_SYNC_KEY` (optional): the key the Minecraft server uses to send player stats and activity. Without it, `/leaderboard` and `/lastseen` receive no updates.
- `STATS_SYNC_PORT` (optional): the port that receives player stats. Defaults to `8080`.

Keep tokens and API keys private. Do not commit them to the repository.
Set `ANNOUNCEMENTS_CHANNEL_ID` and `HOTLINE_CHANNEL_ID` in Railway to their Discord channel IDs. The bot needs permission to view the announcement channel, send messages, embed links, and manage messages.
The bot updates the command-guide message on startup with its restart time, online status, version, command scope, avatar, and current slash-command instructions. If `BOT_INFO_MESSAGE_ID` is not set, it creates a guide message and prints its ID in the startup log. Pin that message and set the ID as a secret for future updates. The bot can only edit messages authored by itself. Non-bot messages in `BOT_CHANNEL_ID` are automatically deleted after one minute; all messages in `ANNOUNCEMENTS_CHANNEL_ID` are deleted after 24 hours. The bot needs the **Manage Messages** permission in both channels.
In `HOTLINE_CHANNEL_ID`, every human post gets a thread with reporting instructions. Each person can have only one open report; extra posts are removed and the author is privately directed to the existing thread. Human replies reset the inactivity timer; the thread and original post are deleted after 24 hours without a human reply. Deleting either the thread or original post manually also deletes its counterpart. Timers, pause state, and resolved state are persisted in `data/hotline_threads.json`, alongside the locations JSON, and restored when the bot starts. People can attach screenshots and other images. On the original post, only members with Discord's **Administrator** permission can react ✅ to resolve the ticket. The owner is notified by DM, and the thread and original post are deleted after one hour. Admins can react 👀 to pause deletion; removing the last admin 👀 resets the 24-hour timer. Other emoji reactions are ignored. The bot needs View Channel, Read Message History, Create Public Threads, Send Messages in Threads, Manage Threads, and Manage Messages in this channel. Keep the `data` directory on persistent storage so hotline timers survive redeployments.

## Server status

Use `/status` for a private card with the last check time, player count, player names and latency. A dash means latency was unavailable. The card distinguishes a confirmed offline server from a failed check. **Refresh** updates the same card for five minutes. Run `/status` again after the buttons expire.

When the server is offline, **Start server** appears next to **Refresh**. The button and `/start` (formerly `/redeploy`) both check the server immediately before calling the existing `POST /api/redeploy` endpoint. If the server is online or status is unavailable, the bot skips the request. A queued start means the service accepted the request. Refresh to see when the server is online. `/start` is available even without the member role.

## Member access and Minecraft whitelist

Members without the member role must use `/connect` in `BOT_CHANNEL_ID` and enter their Minecraft Java username. **The Minecraft server must be running for the whitelist request to work**; if it is offline, use `/start` and retry `/connect` once it is online. McBot sends `POST /api/whitelist` to the trigger app with `TRIGGER_API_KEY` in the `x-api-key` header and `{"user":"PlayerName"}` body. When the trigger app returns a successful HTTP status, McBot saves the Discord user ID and username plus the Minecraft username in `data/connections.json`, then grants role `1587014608831381696`. A Discord account can connect only once, and a Minecraft username cannot be linked to multiple Discord accounts.

All bot commands except `/start` require the member role, and `/connect` is available only to members who do not have it. Discord administrators can use `/disconnect <discord_username>` to remove the linked Minecraft username from the whitelist, revoke the member role, and delete the saved connection. The command matches the Discord username saved at connection time, not the server nickname. The bot needs **Manage Roles**, and its highest role must be above the member role in the Discord role hierarchy. Keep `/app/data` on persistent storage so saved account connections survive container replacement.

## Leaderboard

Use `/leaderboard` to see the top 10 players for every statistic. Choose a statistic to rank every player instead. Replies are private, and long ones are split into several messages to fit Discord's size limit.

Use `/lastseen` to see the latest login and logout events in newest-first order. Each player can have up to two entries: their latest login and latest logout. Add a player name to filter the results; matching is case-insensitive. Leave it empty to see everyone. The stats sync script also reads new join/leave entries from `logs/latest.log` and matches names using `usercache.json`. It sends the activity with the player totals every five minutes. Times are saved by the bot and remain available while the Minecraft server is offline. Activity tracking starts when the updated script runs; older log entries are not imported.

The statistics are play time, mob kills, player kills, deaths, damage dealt, damage taken, blocks mined, diamond ore mined, items crafted, distance travelled, distance walked, elytra distance, jumps, fish caught, animals bred and villager trades. Distance travelled adds up every way of moving except falling. Damage is shown in hearts, and Minecraft only counts melee attacks as damage dealt. Items crafted includes smelted items.

To add a statistic, send its total from `scripts/minecraft-stats-sync.sh` and add it to `LeaderboardStat` in `src/commands/leaderboard.rs`. It appears after the bot is released and the Minecraft server has started again. Discord allows at most 25.

Totals come from the stats files Minecraft keeps for every player who has joined the world, so they are all-time and include offline players. A script next to the Minecraft server sends them to the bot when the server starts and every five minutes after that. The bot saves the latest copy in `data/player_stats.json`, so the command also works while the server is offline. A player whose name is no longer in the server's `usercache.json`, `whitelist.json` or `ops.json` appears as `Unknown` until they join again.

### Railway setup

These steps assume the Minecraft service uses the `itzg/minecraft-server` image.

1. Generate a key, for example with `openssl rand -hex 32`. On the **McBot** service, add it as `STATS_SYNC_KEY`, then deploy.
2. On the **minecraft-server** service, add these variables:
   - `STATS_SYNC_KEY`: `${{McBot.STATS_SYNC_KEY}}`
   - `STATS_SYNC_URL`: `http://${{McBot.RAILWAY_PRIVATE_DOMAIN}}:8080`
3. On the **minecraft-server** service, open **Settings → Deploy** and set **Custom Start Command** to:

   ```
   /bin/bash -c "curl -fsS -m 15 --retry 1000 --retry-delay 30 --retry-all-errors --oauth2-bearer $STATS_SYNC_KEY $STATS_SYNC_URL/api/stats-script | bash & exec /image/scripts/start"
   ```

   If a start command is already set, do not replace it without checking what it does.
4. Redeploy the Minecraft server while nobody is playing. Its log should show `[stats-sync] Sending totals for N player(s) to McBot.`

The script does not need to be copied anywhere. It is built into the bot, and the Minecraft server downloads it each time it starts. If the bot is unreachable, Minecraft still starts and the download keeps retrying.

To undo this, clear the custom start command and redeploy. The script only reads the world's files. Do not give McBot a public domain; the stats endpoint is meant for the private network.

## Locations

Use slash commands in the channel configured by `BOT_CHANNEL_ID`. If a command is run elsewhere, the bot privately points the user to the configured channel. All command responses are private to the person who ran the command.

Use `/help` to privately view the full command guide. Use `/location-add` to save a location, `/location-edit` to update one, `/location-delete` to remove one, and `/locations` to view saved locations privately, optionally filtered by dimension.
All `/location-add` and `/location-edit` fields are required. Editing requires the current location name and replaces its name, coordinates, and dimension. Names are trimmed, repeated spaces are collapsed, and words are title-cased. Names are unique after normalization, so the same location cannot be added or renamed twice. Coordinates must be whole numbers and are always shown as X, Y, Z. The dimension must be `overworld`, `nether`, or `end`.
Locations are stored in `data/locations.json`. When running the Docker image, mount a persistent folder at `/app/data` (for example, `-v ./data:/app/data`) so the file survives container replacement.

## Announcements

Use `/announce` to preview a message privately. Choose **Edit** to revise it, **Cancel** to discard it or **Send** to post in `ANNOUNCEMENTS_CHANNEL_ID` and Minecraft chat. Discord announcements display a notice that they are automatically deleted after 24 hours. The preview expires after three minutes, including time spent editing. Only the original author can confirm. A private receipt shows each delivery result separately.

Minecraft chat shows the author's Minecraft username saved by `/connect`; the Discord post shows their Discord username. Members without a saved connection appear under their Discord username in both places.

The message is trimmed, control characters and newlines are replaced with spaces, and its cleaned length must be 1-256 characters. The optional color can be `gold`, `aqua`, `green`, `red`, `yellow`, `white`, or `gray`; the Discord embed uses the same color. Discord replies are private. If Minecraft is offline, the message still appears in Discord and the command tells you it was sent there only.
