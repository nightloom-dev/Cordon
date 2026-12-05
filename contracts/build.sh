#!/usr/bin/env bash
# Build all Cordon Wasm modules (V1) with embedded schemas.
# Requires: rustup target add wasm32v1-none && cargo install cargo-concordium
set -euo pipefail
cd "$(dirname "$0")"
for pkg in cordon_mandate:cordon-mandate credential_registry:credential-registry mock_cis8004:mock-cis8004; do
  name="${pkg%%:*}"; dir="${pkg##*:}"
  mkdir -p "$dir/concordium-out"
  echo "==> building $name"
  (cd "$dir" && cargo concordium build \
      --schema-json-out concordium-out \
      --schema-base64-out concordium-out/schema.b64 \
      --out concordium-out/module.wasm.v1)
done
echo "Modules:"; ls -l */concordium-out/module.wasm.v1
