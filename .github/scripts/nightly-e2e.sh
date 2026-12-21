#!/usr/bin/env bash
set -euo pipefail

: "${TRIGGER_APP_URL:?Set the TRIGGER_APP_URL secret}"
: "${TRIGGER_API_KEY:?Set the TRIGGER_API_KEY secret}"

base_url="${TRIGGER_APP_URL%/}"
poll_interval=10
idle_seconds=600
shutdown_grace_seconds=30
startup_seconds=60

retry() {
  local attempt=1
  local max_attempts=4
  local status=1
  while ((attempt <= max_attempts)); do
    if "$@"; then
      return 0
    else
      status=$?
    fi
    if ((attempt == max_attempts)); then
      return "$status"
    fi
    echo "::warning::Status request failed (attempt ${attempt}/${max_attempts}); retrying in ${attempt} seconds." >&2
    sleep "$attempt"
    ((attempt += 1))
  done
}

fetch_status_once() {
  local response
  local http_status
  local body

  response=$(curl --connect-timeout 5 --max-time 10 --silent --show-error \
    --write-out $'\n%{http_code}' \
    --header "Authorization: Bearer ${TRIGGER_API_KEY}" \
    "${base_url}/api/status") || return $?

  http_status="${response##*$'\n'}"
  body="${response%$'\n'*}"
  if [[ "$http_status" != "200" ]]; then
    echo "Status endpoint returned HTTP ${http_status}." >&2
    return 1
  fi
  if ! jq -e '(.online | type == "boolean") and (.players | type == "array")' \
    >/dev/null <<<"$body"; then
    echo "Status endpoint returned an unexpected response." >&2
    return 1
  fi

  printf '%s\n' "$body"
}

get_status() {
  retry fetch_status_once
}

wait_until_offline() {
  local idle_since=""

  while true; do
    local status online players now
    status=$(get_status)
    online=$(jq -r '.online' <<<"$status")
    players=$(jq '.players | length' <<<"$status")

    if [[ "$online" == "false" ]]; then
      echo "Server is offline."
      return 0
    fi

    if ((players > 0)); then
      idle_since=""
      echo "Waiting for ${players} player(s) to leave before checking idle shutdown."
    else
      now=$(date +%s)
      if [[ -z "$idle_since" ]]; then
        idle_since="$now"
        echo "Server is empty; monitoring the 600-second idle shutdown."
      elif ((now - idle_since >= idle_seconds + shutdown_grace_seconds)); then
        echo "::error::Server remained online after ${idle_seconds} seconds with no players."
        return 1
      fi
    fi
    sleep "$poll_interval"
  done
}

wait_until_offline

echo "Requesting server start."
start_response=$(curl --connect-timeout 5 --max-time 10 --silent --show-error \
  --write-out $'\n%{http_code}' \
  --request POST \
  --header "Authorization: Bearer ${TRIGGER_API_KEY}" \
  "${base_url}/api/redeploy")
start_status="${start_response##*$'\n'}"
if [[ "$start_status" != "202" && "$start_status" != "409" ]]; then
  echo "::error::Redeploy endpoint returned HTTP ${start_status}; expected 202 or 409."
  exit 1
fi

echo "Waiting up to ${startup_seconds} seconds for the server to come online."
startup_deadline=$((SECONDS + startup_seconds))
while ((SECONDS < startup_deadline)); do
  status=$(get_status)
  if [[ "$(jq -r '.online' <<<"$status")" == "true" ]]; then
    echo "Server is online."
    wait_until_offline
    echo "Nightly server lifecycle test passed."
    exit 0
  fi
  sleep "$poll_interval"
done

echo "::error::Server did not come online within ${startup_seconds} seconds."
exit 1
