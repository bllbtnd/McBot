#!/usr/bin/env bash
set -euo pipefail

if (($# == 0)); then
  echo "Usage: retry.sh command [args...]" >&2
  exit 2
fi

attempt=1
max_attempts=4
while ((attempt <= max_attempts)); do
  if "$@"; then
    exit 0
  else
    status=$?
  fi

  if ((attempt == max_attempts)); then
    exit "$status"
  fi

  echo "::warning::Command failed (attempt ${attempt}/${max_attempts}); retrying in ${attempt} seconds." >&2
  sleep "$attempt"
  ((attempt += 1))
done
