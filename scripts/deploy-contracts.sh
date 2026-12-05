#!/usr/bin/env bash
# Deploy and initialize cordon_mandate and the CIS-4 credential registry on testnet, from the
# Guardian account (GUARDIAN_KEY_PATH), and write their indexes into .env.
#
#   scripts/deploy-contracts.sh              deploy (the modules embedded in the CLI)
#   scripts/deploy-contracts.sh --build      rebuild the Wasm modules first (cargo-concordium)
#   scripts/deploy-contracts.sh --dry-run    print what would be deployed, change nothing
#   scripts/deploy-contracts.sh --cis4 12900,0   reuse an existing CIS-4 registry
set -euo pipefail
source "$(dirname "$0")/lib/env.sh"
cd "$CORDON_ROOT"

build=0
args=()
for a in "$@"; do
  case "$a" in
    --build) build=1 ;;
    -h|--help) sed -n '2,9p' "$0"; exit 0 ;;
    *) args+=("$a") ;;
  esac
done

require_env_file
if [ "$build" = 1 ]; then
  # The CLI embeds contracts/*/concordium-out/module.wasm.v1 at compile time.
  contracts/build.sh
fi

out="$(cordon deploy-contracts "${args[@]}")"
printf '%s\n' "$out"
set_env_from "$out" CORDON_MANDATE_INDEX CORDON_CIS4_INDEX GUARDIAN_ACCOUNT
echo "next: scripts/bootstrap-testnet.sh"
