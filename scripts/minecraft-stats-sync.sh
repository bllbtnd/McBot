#!/usr/bin/env bash
# Runs next to the Minecraft server and sends all-time player totals to McBot.
# McBot serves this file, and the Minecraft server downloads it each time it starts.
# It only reads the world's files. Setup steps are in the README under "Leaderboard".

data_dir="${STATS_DATA_DIR:-/data}"
interval="${STATS_SYNC_INTERVAL:-300}"
last_message=""
log_cursor_file="$data_dir/.mcbot-log-cursor"
pending_log_cursor=""
log_activity="[]"
log_started_before_file=false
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

save_log_cursor() {
  if ! printf '%s\n' "$1" > "${log_cursor_file}.tmp" ||
    ! mv "${log_cursor_file}.tmp" "$log_cursor_file"; then
    log "Could not save the Minecraft log cursor."
    return 1
  fi
}

date_for_log_time() {
  local time="$1" today now
  today=$(date +%F)
  now=$(date +%H:%M:%S)
  if [[ "$time" > "$now" ]]; then
    today=$(date -d yesterday +%F 2>/dev/null || date -v-1d +%F)
  fi

  if date -d "$today $time" +%s >/dev/null 2>&1; then
    date -d "$today $time" +%s
  else
    date -j -f "%Y-%m-%d %H:%M:%S" "$today $time" +%s
  fi
}

read_log_activity() {
  local log_file="$data_dir/logs/latest.log" inode size offset signature stored_inode stored_offset stored_signature
  local names_by_name line time name action uuid timestamp
  local -a events=()

  pending_log_cursor=""
  if [[ ! -f "$log_file" ]]; then
    log_started_before_file=true
    log_activity='[]'
    return
  fi

  inode=$(ls -i "$log_file" | awk '{print $1}')
  size=$(wc -c < "$log_file" | tr -d '[:space:]')
  signature=$(head -c 256 "$log_file" | cksum | awk '{print $1 ":" $2}')
  if [[ -f "$log_cursor_file" ]]; then
    read -r stored_inode stored_offset stored_signature < "$log_cursor_file"
    if [[ "$stored_inode" == "$inode" &&
      "$stored_offset" =~ ^[0-9]+$ &&
      "$size" -ge "$stored_offset" &&
      "$stored_signature" == "$signature" ]]; then
      offset="$stored_offset"
      pending_log_cursor="$inode $size $signature"
    else
      offset=0
      pending_log_cursor="$inode $size $signature"
    fi
  elif [[ "$log_started_before_file" == true ]]; then
    offset=0
    pending_log_cursor="$inode $size $signature"
  else
    offset="$size"
    save_log_cursor "$inode $size $signature" || return 1
    pending_log_cursor=""
  fi
  if [[ "$offset" -ge "$size" ]]; then
    log_activity='[]'
    return
  fi

  names_by_name=$(read_names | jq 'to_entries | map({(.value | ascii_downcase): .key}) | add // {}')
  while IFS= read -r line; do
    if [[ "$line" =~ ^\[([0-9]{2}:[0-9]{2}:[0-9]{2})\].*:\ ([A-Za-z0-9_]{1,16})\ (joined|left)\ the\ game$ ]]; then
      time="${BASH_REMATCH[1]}"
      name="${BASH_REMATCH[2]}"
      action="${BASH_REMATCH[3]}"
      name=$(printf '%s' "$name" | tr '[:upper:]' '[:lower:]')
      uuid=$(jq -r --arg name "$name" '.[$name] // empty' <<<"$names_by_name")
      [[ -n "$uuid" ]] || continue
      timestamp=$(date_for_log_time "$time") || continue
      if [[ "$action" == "joined" ]]; then
        action="join"
      else
        action="leave"
      fi
      events+=("$(jq -cn --arg uuid "$uuid" --arg kind "$action" --argjson timestamp "$timestamp" \
        '{uuid: $uuid, kind: $kind, timestamp: $timestamp}')")
    fi
  done < <(tail -c +$((offset + 1)) "$log_file")

  log_activity=$(printf '%s\n' "${events[@]}" | jq -s '.')
}

sync_stats() {
  local stats_dir payload activity error
  read_log_activity || return 1

  if ! stats_dir=$(find_stats_dir); then
    log "No player stats files found in $data_dir yet."
    return 1
  fi

  activity="$log_activity"
  payload=$(read_all_players "$stats_dir" |
    jq -cs --slurpfile names <(read_names) \
      --argjson activity "$activity" \
      '{players: map(. + {name: $names[0][.uuid]}), activity: $activity}') || return 1

  if error=$(curl --fail --silent --show-error --max-time 15 --output /dev/null \
    --request PUT \
    --header "Authorization: Bearer ${STATS_SYNC_KEY}" \
    --header "Content-Type: application/json" \
    --data-binary @- \
    "${STATS_SYNC_URL%/}/api/player-stats" <<<"$payload" 2>&1); then
    log "Sending totals for $(jq '.players | length' <<<"$payload") player(s) to McBot."
    if [[ -n "$pending_log_cursor" ]]; then
      save_log_cursor "$pending_log_cursor" || return 1
      log_started_before_file=false
    fi
  else
    log "Could not send stats: $error"
    return 1
  fi
}

main() {
  if [[ -z "$STATS_SYNC_URL" || -z "$STATS_SYNC_KEY" ]]; then
    log "STATS_SYNC_URL and STATS_SYNC_KEY must be set. Stats will not be sent."
    exit 1
  fi

  while true; do
    if sync_stats; then
      sleep "$interval"
    else
      sleep 30
    fi
  done
}

# Called on the last line so a download that was cut off runs nothing.
main
