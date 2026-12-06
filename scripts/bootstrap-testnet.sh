#!/usr/bin/env bash
# The demo's testnet actors, after scripts/deploy-contracts.sh:
#   1. the Lock Account: keys k0..k3 on credential 0, keyThreshold 2, funded with EUDemo
#      (cordon lock-setup; generated keys go to secrets/lock-keys.json);
#   2. the agents and merchants in the CIS-8004 Agent Registry (cordon register-agents,
#      manifest scripts/agents.json, from scripts/agents.example.json), with the cards the
#      registry holds the hashes of (scripts/registered-cards.ts -> data/registered-cards/);
#   3. the values they produce, written into .env.
#
# A card names its own token id, which the registry assigns: register once, put the token
# ids (and owners, wallets, origin) into apps/merchants/registry.json, add each "tokenId" to
# scripts/agents.json, then run with --skip-lock again: the second pass rewrites the cards
# and points each token at its card's new hash (set_agent_uri). The merchants app must serve
# the cards at the manifest's agentUri, byte for byte (pnpm --filter @cordon/merchants cards).
#
#   scripts/bootstrap-testnet.sh [--dry-run] [--skip-lock] [--skip-agents]
#
# Files (testnet wallet exports, kept out of git under secrets/):
#   LOCK_KEY    the fresh account that becomes the Lock Account   (default secrets/lock.export)
#   FUND_FROM   an account holding EUDemo that funds it           (default secrets/principal.export)
#   MANIFEST    the agents to register                            (default scripts/agents.json)
set -euo pipefail
source "$(dirname "$0")/lib/env.sh"
cd "$CORDON_ROOT"

LOCK_KEY="${LOCK_KEY:-secrets/lock.export}"
FUND_FROM="${FUND_FROM:-secrets/principal.export}"
MANIFEST="${MANIFEST:-scripts/agents.json}"
AMOUNT="${AMOUNT:-50000000}"

dry=()
skip_lock=0
skip_agents=0
for a in "$@"; do
  case "$a" in
    --dry-run) dry=(--dry-run) ;;
    --skip-lock) skip_lock=1 ;;
    --skip-agents) skip_agents=1 ;;
    -h|--help) sed -n '2,22p' "$0"; exit 0 ;;
    *) die "unknown option $a" ;;
  esac
done

require_env_file
[ -n "${CORDON_MANDATE_INDEX:-}" ] || die "CORDON_MANDATE_INDEX is empty: run scripts/deploy-contracts.sh first"
[ -f "${GUARDIAN_KEY_PATH:-}" ] || die "GUARDIAN_KEY_PATH (${GUARDIAN_KEY_PATH:-unset}) is not a file"

echo "==> status"
cordon status || echo "  (the services are not running: fine for the bootstrap)"

if [ "$skip_lock" = 0 ]; then
  echo "==> lock account"
  [ -f "$LOCK_KEY" ] || die "$LOCK_KEY is missing: export a fresh testnet account there (or set LOCK_KEY)"
  fund=()
  if [ -f "$FUND_FROM" ]; then
    fund=(--fund-from "$FUND_FROM" --amount "$AMOUNT")
  else
    echo "  $FUND_FROM is missing: the Lock Account is not funded (set FUND_FROM to fund it)"
  fi
  out="$(cordon lock-setup --lock-key "$LOCK_KEY" --keys-out secrets/lock-keys.json "${fund[@]}" "${dry[@]}")"
  printf '%s\n' "$out"
  if [ "${#dry[@]}" -eq 0 ]; then
    set_env_from "$out" DEMO_LOCK_ACCOUNT DEMO_AGENT_K2_PRIVKEY_HEX
  fi
fi

if [ "$skip_agents" = 0 ]; then
  echo "==> agent registry"
  if [ ! -f "$MANIFEST" ]; then
    cp scripts/agents.example.json "$MANIFEST"
    echo "  wrote $MANIFEST from scripts/agents.example.json: check the key paths, then run again"
    exit 1
  fi
  pnpm --silent --filter @cordon/merchants cards >/dev/null
  pnpm --silent exec tsx scripts/registered-cards.ts >/dev/null
  out="$(cordon register-agents --manifest "$MANIFEST" "${dry[@]}")"
  printf '%s\n' "$out"
  if [ "${#dry[@]}" -eq 0 ]; then
    set_env_from "$out" DEMO_AGENT_TOKEN_ID DEMO_SUBAGENT_SOL_TOKEN_ID MERCHANT_A_BADGE MERCHANT_B_BADGE
  fi
fi

cat <<'NEXT'

==> next
  1. Start the services:   cargo run --release -p cordon-guardian   and   -p cordon-facilitator
  2. pnpm exec tsx scripts/dashboard-env.ts, then open the dashboard (pnpm dev:dashboard),
     verify the principal and create the mandate with the principal's wallet; put its id
     in DEMO_MANDATE_ID.
  3. Merchants on the real backend: pnpm dev:merchants; then the demo: pnpm e2e
NEXT
