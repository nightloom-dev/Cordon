# Cordon

**Spending limits that hold even when your AI agent is hacked, for agents that pay on Concordium.**

Give an agent a budget in a euro stablecoin. It buys on its own within the limits you set,
proves you are an adult in the EU when a shop has to ask, and comes to you only for purchases
above the amount you chose. Publish the agent's private key on a screen and the money still
cannot move: one signature is not enough, and the second is given only to purchases your
mandate permits.

The money sits on your own Concordium account with four keys, any two of which sign. You hold
two, the agent holds one, and Cordon's co-signer holds the fourth and adds it only to a
payment your mandate allows.

Built for the Concordium Trusted Agents Hackathon (Encode Club, December 2026). Run
`pnpm dev:dashboard` and open `localhost:3000`: the landing page lets you put four requests to
the lock, and `/dashboard` is the principal's side.

## The problem

An agent that can pay holds a key. A prompt injection, a bad plugin or a leaked key then
drains the wallet. The usual answers each give something up:

- limits checked in the agent's own code stop nothing once the key is out;
- an escrow contract cannot hold protocol-level tokens (PLT) on Concordium, and a contract
  full of other tokens is a honeypot;
- a person approving every payment is not an autonomous agent;
- a gateway that checks the payee's badge advises the agent, and a thief holding the key never
  asks it.

## How Cordon works

The money stays on an ordinary Concordium account in the principal's custody, the **lock
account**: one credential, four keys, two needed to sign.

| Key | Holder | What it is for |
| --- | --- | --- |
| `k0` | the principal's wallet | managing the mandate, approving large purchases, the kill switch |
| `k1` | the principal, offline | recovery: `k0 + k1` withdraw everything without anyone else |
| `k2` | the agent | one of the two signatures a payment needs |
| `k3` | the Guardian | the other one, given only to a payment the mandate allows |

A payment is an x402 `exact` payment in a sponsored transaction, so the lock account holds the
stablecoin and no CCD at all.

```text
agent ── GET ──────────────▶ merchant            402: price, badge, what must be proven
agent ── prove ────────────▶ Guardian            a presentation bound to this one order
agent ── payment signed k2 ▶ Guardian            badge checks, then the mandate's rules
                             Guardian ── k3 ───▶ agent        or a refusal, logged either way
agent ── payment ──────────▶ merchant ─────────▶ facilitator  sponsor signature, settlement
```

The Guardian signs exactly one kind of transaction: a `TokenUpdate` with a single transfer.
Before it signs, it checks the merchant against the Agent Registry (CIS-8004): the badge is
active, the Agent Card is byte for byte the one registered, and the account to be paid is the
merchant's registered wallet. Then the mandate contract's rules: scope, limits per payment and
per day, the total cap, the consent threshold, and whether the mandate or any mandate above it
was revoked.

- **Sub-mandates.** An agent can hand another agent a share of its budget, never wider than
  its own. Revoking a mandate stops every mandate below it in one write.
- **Proofs without the person.** The agent holds a delegation credential (CIS-4) and proves
  statements about its principal in zero knowledge, bound to one order by a nonce.
- **An audit log of every decision**, allowed or refused, hash-chained, with Merkle roots
  anchored on chain and inclusion proofs anyone can check in a browser.
- **A path to protocol-level locks.** A mandate exports as a Protocol 11 `LockConfigV0`.

## What is in this repository

```text
packages/cordon-sdk   wire formats, payment transactions, proofs, typed clients, mock backend
packages/cordon-mcp   MCP server: six tools for Claude Code, Cursor, LangGraph
apps/merchants        two x402 merchants, three rogue endpoints, byte-exact Agent Cards
apps/dashboard        the site: a landing page at / and the principal's dashboard at /dashboard
scripts/e2e-demo.ts   the whole demo as one script: purchases, attacks, consent, kill, audit
docs/                 wire formats, path to production, demo script
contracts/            the mandate contract (Rust, Wasm) and the CIS-4 credential registry
backend/              the Guardian, the facilitator and the `cordon` operator CLI (Rust)
```

## Run it locally

Node 22 and pnpm.

```bash
pnpm install
pnpm e2e --mock        # the whole demo in one process: 21 checks
pnpm dev:mock          # mock Guardian :4001, mock facilitator :4002, merchants :4010
pnpm dev:dashboard     # the site on :3000, the dashboard at /dashboard (PORT=3100 for another port)
pnpm check             # lint, types, tests
```

`pnpm dev:mock` runs the TypeScript side against a stand-in for the Guardian and facilitator
(`packages/cordon-sdk/src/mock.ts`). It applies the mandate's rules in the contract's order
and signs with real Ed25519 keys, but nothing it reports is on a chain: the dashboard says so
in its header, and no mock answer carries an explorer link.

### The Rust Guardian and facilitator

Rust (stable) and the Node setup above.

```bash
cargo run -p cordon-cli -- dev   # Guardian :4001 + facilitator :4002 on a simulated chain
pnpm dev:merchants               # the merchants :4010, against them
pnpm e2e                         # the same 21 checks, against the Rust services
```

`cordon dev` runs the real services on an in-memory Concordium: the compiled mandate and
CIS-4 contracts, real signatures, the account's key threshold, real zero-knowledge
presentations. It registers the merchants of `apps/merchants/registry.json` in a simulated
Agent Registry and answers the mock endpoints, so the dashboard and the e2e script work against
it unchanged. For testnet see [backend/README.md](backend/README.md).

### Connect an agent

```json
{
  "mcpServers": {
    "cordon": {
      "command": "/path/to/Cordon/node_modules/.bin/tsx",
      "args": ["/path/to/Cordon/packages/cordon-mcp/src/main.ts"],
      "env": { "GUARDIAN_URL": "http://localhost:4001", "CORDON_MANDATE_ID": "1" }
    }
  }
}
```

Tools: `cordon_get_mandate`, `cordon_verify_merchant`, `cordon_pay_x402`,
`cordon_sub_delegate`, `cordon_request_consent`, `cordon_get_audit_proof`. On the live network
set `DEMO_AGENT_K2_PRIVKEY_HEX` instead of `CORDON_MANDATE_ID`, and `CORDON_AGENT_KEYS` to the
key exports of the agents that sub-delegate and receive (`secrets/orchestrator.export,
secrets/subagent-sol.export`): `cordon_sub_delegate` sends `sub_delegate` from the parent's
agent account, and a refusal stays on chain with the contract's code.

### What the demo shows

| Check | Expected |
| --- | --- |
| Dataset from Merchant A, 2.00 | paid |
| Wine from Merchant B, 12.00, buyer over 18 and in the EU | paid, proven by the agent alone |
| The same presentation on another order | `INVALID_CHALLENGE` |
| Transfer with the leaked agent key alone | refused by the network: one signature of two |
| Changing the account's keys with it | `FORBIDDEN_TX_TYPE` |
| Payee with no badge (prompt injection) | `RecipientNotEligible` |
| Merchant whose Agent Card changed by one byte | `CARD_HASH_MISMATCH` |
| Clone of Merchant A paid at another account | `PAYTO_WALLET_MISMATCH` |
| Sub-agent delegating more than it has | `AttenuationViolation` |
| Purchase of 18.00, above the 15.00 threshold | `HumanConsentRequired`, then paid once approved |
| Anything after the kill switch | `MandateOrAncestorRevoked`, `CREDENTIAL_REVOKED` |
| Inclusion proof of a blocked attack | verifies; a forged entry does not |

## Status

| Part | State |
| --- | --- |
| SDK, MCP server, merchants, dashboard, end-to-end script | working against the mock backend; `pnpm check` is green |
| Mandate contract, Guardian, facilitator, operator CLI (Rust) | merged; `pnpm e2e` passes 21 of 21 against `cordon dev`; `cargo test` is green |
| Run on Concordium testnet | scripts ready (`scripts/deploy-contracts.sh`, `scripts/bootstrap-testnet.sh`); links go in the table below |

## Testnet artifacts

| What | Link |
| --- | --- |
| Lock account: 4 keys, threshold 2, stablecoin and 0 CCD | to be added after the testnet run |
| Mandate contract and its transactions | to be added |
| Delegation credential registry (CIS-4) | to be added |
| Agent and merchant registrations (CIS-8004, CIS-8) | to be added |
| Sponsored payments with the mandate memo | to be added |
| Audit roots anchored with `register_data` | to be added |

## cordon-mandate v1

The demo's Agent Cards carry an A2A extension with this URI,
`https://github.com/nightloom-dev/Cordon#cordon-mandate-v1`, next to the Verified by Concordium
badge. For an agent it says the agent spends under a Cordon mandate. For a merchant it says
which scope bit a purchase falls under and which statements about the buyer it requires.
A merchant repeats the same in `extra.cordonMandate` of its x402 requirement; the format is in
[docs/WIRE.md](docs/WIRE.md).

## More

- [docs/WIRE.md](docs/WIRE.md): wire formats and the test vector
- [docs/PATH_TO_PRODUCTION.md](docs/PATH_TO_PRODUCTION.md): who stands behind it, who holds the keys, what the user sees
- [docs/DEMO_SCRIPT.md](docs/DEMO_SCRIPT.md): the three-minute demo, second by second
