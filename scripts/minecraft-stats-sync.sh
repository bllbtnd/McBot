#!/usr/bin/env bash
# Runs next to the Minecraft server and sends all-time player totals to McBot.
# McBot serves this file. The Minecraft server downloads it at each start, and the script
# replaces itself while running when McBot has a different version.
# It only reads the world's files. Setup steps are in the README under "Leaderboard".

data_dir="${STATS_DATA_DIR:-/data}"
interval="${STATS_SYNC_INTERVAL:-300}"
last_message=""
current_script=""
# A space or line break copied along with the key would make every request fail.
STATS_SYNC_KEY="${STATS_SYNC_KEY//[[:space:]]/}"

# Repeated messages are skipped so the server log stays readable.
log() {
  if [[ "$1" != "$last_message" ]]; then
    echo "[stats-sync] $1"
    last_message="$1"
  fi
}

find_stats_dir() {
  local level dir
  level=$(sed -n 's/^level-name=//p' "$data_dir/server.properties" 2>/dev/null | tr -d '\r' | tail -n 1)
  level="${level:-world}"
  # Minecraft 26.1 moved the files from stats to players/stats.
  for dir in "$data_dir/$level/players/stats" "$data_dir/$level/stats"; do
    if compgen -G "$dir/*.json" >/dev/null; then
      echo "$dir"
      return 0
    fi
  done
  return 1
}

read_player() {
  jq -ce --arg uuid "$(basename "$1" .json)" '
    def total: map(numbers) | add // 0;
    (.stats["minecraft:custom"] // {}) as $custom
    | (.stats["minecraft:mined"] // {}) as $mined
    | {
        uuid: ($uuid | ascii_downcase),
        play_ticks: ($custom["minecraft:play_time"] // $custom["minecraft:play_one_minute"] // 0),
        mob_kills: ($custom["minecraft:mob_kills"] // 0),
        player_kills: ($custom["minecraft:player_kills"] // 0),
        deaths: ($custom["minecraft:deaths"] // 0),
        damage_dealt: ($custom["minecraft:damage_dealt"] // 0),
        damage_taken: ($custom["minecraft:damage_taken"] // 0),
        blocks_mined: ([$mined[]] | total),
        diamond_ore_mined: ([$mined["minecraft:diamond_ore", "minecraft:deepslate_diamond_ore"]] | total),
        items_crafted: ([(.stats["minecraft:crafted"] // {})[]] | total),
        # Every way of moving except falling.
        travel_cm: ([$custom | to_entries[]
          | select((.key | endswith("_one_cm")) and .key != "minecraft:fall_one_cm") | .value] | total),
        walk_cm: ($custom["minecraft:walk_one_cm"] // 0),
        elytra_cm: ($custom["minecraft:aviate_one_cm"] // 0),
        jumps: ($custom["minecraft:jump"] // 0),
        fish_caught: ($custom["minecraft:fish_caught"] // 0),
        animals_bred: ($custom["minecraft:animals_bred"] // 0),
        villager_trades: ($custom["minecraft:traded_with_villager"] // 0)
      }' "$1" 2>/dev/null
}

read_all_players() {
  local file
  for file in "$1"/*.json; do
    # A file can be caught halfway through a save, so try it once more.
    read_player "$file" || { sleep 1; read_player "$file"; } ||
      echo "[stats-sync] Skipped unreadable file $(basename "$file")" >&2
  done
}

read_names() {
  local file
  for file in whitelist.json ops.json usercache.json; do
    jq -c '.[] | select(.uuid and .name) | {key: (.uuid | ascii_downcase), value: .name}' \
      "$data_dir/$file" 2>/dev/null
  done | jq -s 'from_entries'
}

sync_stats() {
  local stats_dir payload error
  if ! stats_dir=$(find_stats_dir); then
    log "No player stats files found in $data_dir yet."
    return 1
  fi

  payload=$(read_all_players "$stats_dir" |
    jq -cs --slurpfile names <(read_names) \
      '{players: map(. + {name: $names[0][.uuid]})}') || return 1

  if error=$(curl --fail --silent --show-error --max-time 15 --output /dev/null \
    --request PUT \
    --header "Authorization: Bearer ${STATS_SYNC_KEY}" \
    --header "Content-Type: application/json" \
    --data-binary @- \
    "${STATS_SYNC_URL%/}/api/player-stats" <<<"$payload" 2>&1); then
    log "Sending totals for $(jq '.players | length' <<<"$payload") player(s) to McBot."
  else
    log "Could not send stats: $error"
    return 1
  fi
}

# Checks McBot for a different version and switches to it, so a release needs no server restart.
update_script() {
  local latest
  latest=$(curl --fail --silent --max-time 15 \
    --header "Authorization: Bearer ${STATS_SYNC_KEY}" \
    "${STATS_SYNC_URL%/}/api/stats-script") || return 0
  if [[ -z "$latest" || "$latest" == "$current_script" ]]; then
    return 0
  fi

  if [[ -n "$current_script" ]]; then
    # Keep the working version if the new one cannot be read as a script.
    bash -n <<<"$latest" 2>/dev/null || return 0
    log "Updating to the new version from McBot."
    exec bash -c "$latest"
  fi
  current_script="$latest"
}

main() {
  if [[ -z "$STATS_SYNC_URL" || -z "$STATS_SYNC_KEY" ]]; then
    log "STATS_SYNC_URL and STATS_SYNC_KEY must be set. Stats will not be sent."
    exit 1
  fi

  while true; do
    update_script
    if sync_stats; then
      sleep "$interval"
    else
      sleep 30
    fi
  done
}

# Called on the last line so a download that was cut off runs nothing.
main
