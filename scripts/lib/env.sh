# Shared helpers for the testnet scripts (sourced, not run).

# The repository root, whatever the caller's directory.
CORDON_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ENV_FILE="${ENV_FILE:-$CORDON_ROOT/.env}"

die() { echo "error: $*" >&2; exit 1; }

# Check .env and export its variables (the CLI then sees the same file this script edits).
require_env_file() {
  [ -f "$ENV_FILE" ] || die "$ENV_FILE is missing: cp .env.example .env and fill in the keys"
  set -a
  # shellcheck disable=SC1090
  source "$ENV_FILE"
  set +a
}

# set_env KEY=VALUE: replace the KEY line of .env, or append one.
set_env() {
  local key="${1%%=*}" val="${1#*=}"
  [ -n "$key" ] || return 0
  if grep -qE "^${key}=" "$ENV_FILE"; then
    awk -v k="$key" -v v="$val" 'index($0, k "=") == 1 { print k "=" v; next } { print }' \
      "$ENV_FILE" > "$ENV_FILE.tmp" && mv "$ENV_FILE.tmp" "$ENV_FILE"
  else
    printf '%s\n' "$1" >> "$ENV_FILE"
  fi
  echo "  .env: $key set"
}

# set_env_from OUTPUT KEY...: copy each `KEY=value` line of a command's output into .env.
set_env_from() {
  local out="$1"; shift
  local key line
  for key in "$@"; do
    line="$(printf '%s\n' "$out" | grep -E "^${key}=" | tail -n 1 || true)"
    [ -n "$line" ] && set_env "$line"
  done
  return 0
}

# The operator CLI, built once in release mode.
cordon() {
  cargo run --quiet --release --manifest-path "$CORDON_ROOT/Cargo.toml" -p cordon-cli -- "$@"
}
