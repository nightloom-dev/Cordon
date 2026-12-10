# Cordon backend (Rust)

| Crate | What it is |
| --- | --- |
| `cordon-core` | wire types: sponsored `TokenUpdate` transactions (byte-compatible with `@concordium/web-sdk`), the CBOR memo, x402 requirements, the mandate contract's types, the 5-check CIS-8004 badge verifier, the audit Merkle tree, P11 `LockConfigV0`; the ledger trait with a gRPC node and an in-memory chain that runs the real contract Wasm |
| `cordon-zk` | the CIS-4 delegation credential, its zero-knowledge presentations bound to one order, Verify & Access requests and attestations |
| `cordon-guardian` | `:4001`: the co-signer (`k3`), the mandate index, consent, revocation, the audit log with on-chain anchors, the leaked-key attack demo |
| `cordon-facilitator` | `:4002`: x402 `exact` on Concordium, the fee sponsor, verify and settle |
| `cordon-cli` | `cordon`: the dev stack, contract deployment, lock account setup, agent registration, the attack, P11 export |

The contracts are a separate workspace in `../contracts` (`wasm32v1-none`); `contracts/build.sh`
builds them, and the backend embeds the modules at compile time.

## On a simulated chain

```bash
cargo run -p cordon-cli -- dev              # Guardian :4001 + facilitator :4002
cargo run -p cordon-cli -- dev --seed       # ... with a mandate already created
cargo run -p cordon-cli -- dev --registry none   # built-in merchants instead of apps/merchants
```

Everything but the network is real: the compiled `cordon_mandate` and CIS-4 contracts, the
lock account's 2-of-4 threshold, Ed25519 signatures, the sponsor, ZK presentations. The
Guardian plays the principal's wallet there (`/api/dev/*`, and the SDK's `/mock/*` endpoints),
and `GET /health` says `"mock": true`. With `pnpm dev:merchants` and `pnpm e2e` from the
repository root, the end-to-end demo runs against it (21 checks).

## On testnet

1. `cp .env.example .env`; put the testnet wallet exports under `secrets/` (gitignored):
   the Guardian (`GUARDIAN_KEY_PATH`, also the CIS-4 issuer by default), the sponsor
   (`SPONSOR_KEY_PATH`, holds CCD), a fresh account for the lock account, a principal account
   holding EUDemo, one account per agent and merchant.
2. `scripts/deploy-contracts.sh` deploys `cordon_mandate` and a CIS-4 registry and writes their
   indexes into `.env` (`--dry-run` first; `--build` rebuilds the Wasm).
3. `scripts/bootstrap-testnet.sh` sets up the lock account (`k0..k3`, threshold 2, funded) and
   registers the agents and merchants of `scripts/agents.json` (from
   `scripts/agents.example.json`) in the CIS-8004 registry; the values land in `.env`.
4. `cargo run --release -p cordon-guardian` and `cargo run --release -p cordon-facilitator`
   (`CORDON_LEDGER=grpc`); `cargo run -p cordon-cli -- status` checks both.
5. `pnpm exec tsx scripts/dashboard-env.ts` writes the dashboard's public settings
   (`apps/dashboard/.env.local`); add `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID` (a Reown project
   that allows the dashboard's domain). Then `pnpm dev:dashboard`, with the Concordium Browser
   Wallet on the principal's account. Verify with the Concordium ID app: the page pairs with it
   over WalletConnect, the Guardian anchors a request bound to that connection (VRA), the app
   answers with a zero-knowledge presentation, and the Guardian checks it on the node and
   anchors the audit (VAA). Then set the limits and issue: the wallet signs
   `create_mandate`, and the Guardian anchors the consent and issues the agent's credential.
   Sub-mandates, approvals and the kill switch are signed by the wallet the same way.
6. Put the new mandate's id in `DEMO_MANDATE_ID`; then `pnpm e2e`.

Other commands: `cordon keygen`, `cordon attack-leaked-key --mandate <id>`,
`cordon migrate --pll --mandate <id>`; `cordon --help` lists them all.

## Demo sessions

With `GUARDIAN_DEMO_SESSIONS=true` a visitor needs no wallet: `POST /api/demo/session` gives
them a sub-mandate of `DEMO_MANDATE_ID` on a holder key of its own, with
`GUARDIAN_DEMO_SESSION_CAP` to spend (0.50 by default) for an hour, and a token. The dashboard
keeps the token and shows that mandate only; its agent runs in the page, signing with the lock
account's published `k2`, and buys from the merchants under `/demo`, where everything costs a
hundredth. Approving a held purchase and the kill switch go to
`/api/demo/session/:id/approve` and `/revoke` with the token, and the Guardian sends
`approve_consent` and `revoke_branch` itself.

This is a guided demo, not self-custody: it works only where the Guardian's account is the root
principal of the demo's mandate. Twenty sessions are open at most, two for one address
(the last hop of `X-Forwarded-For`); a session that ends or lapses is revoked and its unspent
budget reclaimed for the parent (`session.rs`).

## Tests

```bash
cargo test --workspace                       # unit, the SDK test vector, the Guardian e2e
(cd contracts && cargo test)                 # the mandate contract
```

`cordon-core/tests/sdk_vector.rs` checks the transaction against the SDK's
`packages/cordon-sdk/test/fixtures/payment-vector.json`: canonical JSON, request hash, sign
digest, signature and the JSON form, byte for byte.
