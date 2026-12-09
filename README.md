<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/brand/cordon-mark-on-dark.svg">
  <img src="docs/brand/cordon-mark-on-light.svg" width="96" alt="Cordon">
</picture>

<h1>Cordon</h1>

<h3>Spending limits that hold even when your AI agent is hacked</h3>

<p>
<b>A co-signed allowance for AI agents that pay on Concordium.</b><br>
The money stays on the principal's own account with four keys, any two of which sign. The agent
holds one, Cordon's Guardian holds another and adds it only to payments the mandate allows.
Publish the agent's key on a screen and the money still cannot move.
</p>

<p>Website: <a href="https://cordon-web-beryl.vercel.app"><b>cordon-web-beryl.vercel.app</b></a> · Demo video: <a href="https://youtu.be/4gPIFNvIgtY"><b>youtu.be/4gPIFNvIgtY</b></a></p>

<p>
<a href="https://www.mozilla.org/MPL/2.0/"><img alt="License: MPL-2.0" src="https://img.shields.io/badge/license-MPL--2.0-blue"></a>
<a href="https://github.com/nightloom-dev/Cordon/actions/workflows/deploy-dashboard.yml"><img alt="Deploy" src="https://img.shields.io/github/actions/workflow/status/nightloom-dev/Cordon/deploy-dashboard.yml?branch=main&label=deploy"></a>
<img alt="Concordium testnet" src="https://img.shields.io/badge/Concordium-testnet-c9a75c">
<img alt="Node 22+" src="https://img.shields.io/badge/node-%E2%89%A522-339933?logo=nodedotjs&logoColor=white">
<img alt="Rust stable" src="https://img.shields.io/badge/rust-stable-dea584?logo=rust&logoColor=white">
<a href="https://github.com/nightloom-dev/Cordon/commits/main"><img alt="Last commit" src="https://img.shields.io/github/last-commit/nightloom-dev/Cordon"></a>
</p>

<p>
<a href="#status">Status</a> ·
<a href="#how-it-works">How it works</a> ·
<a href="#architecture">Architecture</a> ·
<a href="#getting-started">Getting started</a> ·
<a href="#connect-an-agent">Connect an agent</a> ·
<a href="#testing">Testing</a> ·
<a href="#security-model">Security</a> ·
<a href="#documentation">Documentation</a>
</p>

<img src="docs/screenshots/landing.png" alt="Cordon landing page: the lock account with four keys, any two of which sign" width="100%">

</div>

<br>

Built for the [Concordium Trusted Agents Hackathon](https://www.encodeclub.com/programmes/concordium-trusted-agents-hackathon)
(Encode Club, December 2026).

## Status

| Part | State |
| --- | --- |
| TypeScript SDK, MCP server, merchants, end-to-end script | `pnpm check` green; `pnpm e2e --mock` passes 21 of 21 |
| Dashboard | [live](https://cordon-web-beryl.vercel.app), deployed to Vercel on every push to `main`; the principal signs with the Concordium Browser Wallet on testnet |
| Mandate contract, Guardian, facilitator, operator CLI (Rust) | `cargo test` green; `pnpm e2e` passes 21 of 21 against `cordon dev`, a simulated chain running the compiled contracts |
| Full run on Concordium testnet | live since 9 December: [mandate contract](https://testnet.ccdscan.io/?dcount=1&dentity=contract&dcontractAddressIndex=13371&dcontractAddressSubIndex=0) `<13371,0>`, [CIS-4 registry](https://testnet.ccdscan.io/?dcount=1&dentity=contract&dcontractAddressIndex=13370&dcontractAddressSubIndex=0) `<13370,0>`, [Agent Registry](https://testnet.ccdscan.io/?dcount=1&dentity=contract&dcontractAddressIndex=12802&dcontractAddressSubIndex=0) `<12802,0>`; `pnpm e2e` on testnet: both purchases paid with two signatures, every attack refused, the audit proof verifies |

## The problem

An agent that can pay holds a key. A prompt injection, a malicious plugin or a leaked key then
drains the wallet. The usual answers each give something up:

| Where the limit lives | Leaked key | Prompt injection | Cost |
| --- | --- | --- | --- |
| In the agent's own code | everything moves | holds only while the code runs | the key is still a whole key |
| In an escrow contract | bounded by the contract | bounded by the contract | money pools in one target; a contract cannot hold a Concordium PLT |
| In a person approving each payment | holds only if the approval is a required signature | holds | the agent is no longer autonomous |
| In a gateway checking the payee | everything moves | holds only if the agent asks | advises the agent, a thief never asks |
| **In the account's keys (Cordon)** | **nothing moves on that key** | **bounded by the mandate** | the co-signer must be online for the agent to pay |

## How it works

The money stays on an ordinary Concordium account in the principal's custody, the **lock
account**: one credential, four keys, threshold two.

| Key | Holder | Purpose |
| --- | --- | --- |
| `k0` | principal's wallet | manage the mandate, approve large purchases, kill switch |
| `k1` | principal, offline | recovery: `k0 + k1` withdraw everything without anyone else |
| `k2` | the agent | one of the two signatures a payment needs |
| `k3` | Cordon's Guardian | the other one, given only to a payment the mandate allows |

A payment is an x402 `exact` payment in a sponsored transaction, so the lock account holds the
euro stablecoin and no CCD at all.

```mermaid
sequenceDiagram
    autonumber
    participant A as Agent (k2)
    participant M as Merchant
    participant G as Guardian (k3)
    participant F as Facilitator
    participant C as Concordium
    A->>M: GET resource
    M-->>A: 402: price, badge, statements to prove
    A->>G: ZK presentation bound to this order
    A->>G: TokenUpdate signed with k2
    G->>C: badge in CIS-8004, mandate rules
    alt within the mandate
        G-->>A: co-signature k3
        A->>M: payment signed k2 + k3
        M->>F: verify and settle
        F->>C: sponsored transfer
        M-->>A: resource
    else outside it
        G-->>A: refusal code
    end
    Note over G,C: every decision is logged, Merkle roots anchored with register_data
```

The Guardian signs exactly one kind of transaction: a `TokenUpdate` with a single transfer.
Before it signs, it checks:

1. **The merchant**, against the Agent Registry (CIS-8004): the badge is active, the Agent Card
   is byte for byte the one registered, the account to be paid is the merchant's registered
   wallet.
2. **The mandate**, with the contract's own rules: scope, limits per payment and per day, the
   total cap, the consent threshold, and whether this mandate or any above it was revoked.
3. **The proof**, when the merchant asks for one: a zero-knowledge presentation from the agent's
   CIS-4 delegation credential, bound to this order by a nonce.

### Features

- **Sub-mandates.** An agent can hand another agent a share of its budget, never wider than its
  own. Revoking a mandate stops every mandate below it in one write.
- **Proofs without the person.** The agent proves statements about its principal (over 18,
  resident in the EU) in zero knowledge. The merchant learns nothing else.
- **Human consent above a threshold.** Purchases above the amount the principal set wait for an
  approval in the dashboard, signed by the principal's wallet.
- **Audit log of every decision**, allowed or refused: hash-chained, Merkle roots anchored on
  chain, inclusion proofs verifiable in the browser.
- **Kill switch.** One button revokes the mandate, every sub-mandate and the agent's credential.
- **Path to protocol-level locks.** A mandate exports as a Protocol 11 `LockConfigV0`.

## Architecture

```mermaid
flowchart LR
    P(["Principal"]) --> D["Dashboard<br/>Next.js + Browser Wallet"]
    AG(["AI agent"]) --> MCP["cordon-mcp"] --> SDK["cordon-sdk"]
    SDK -- "x402" --> MER["Merchants :4010"]
    SDK -- "co-sign request" --> G["Guardian :4001"]
    MER -- "settle" --> F["Facilitator :4002"]
    D --> G
    D -- "create_mandate, revoke" --> CH[("Concordium<br/>mandate contract · CIS-4 · CIS-8004")]
    G --> CH
    F --> CH
```

| Path | What it is |
| --- | --- |
| [`packages/cordon-sdk`](packages/cordon-sdk) | wire formats, payment transactions, proofs, typed clients, mock backend |
| [`packages/cordon-mcp`](packages/cordon-mcp) | MCP server with six tools for Claude Code, Cursor, LangGraph |
| [`apps/dashboard`](apps/dashboard) | the website: landing page at `/`, the principal's dashboard at `/dashboard` |
| [`apps/merchants`](apps/merchants) | two x402 merchants, three rogue endpoints, byte-exact Agent Cards |
| [`backend`](backend) | Rust: Guardian, facilitator, `cordon` operator CLI, core types, ZK ([details](backend/README.md)) |
| [`contracts`](contracts) | Concordium smart contracts (Rust → Wasm): `cordon-mandate`, the CIS-4 credential registry, a CIS-8004 test double |
| [`scripts`](scripts) | the end-to-end demo, mock stack, testnet deployment and bootstrap |
| [`docs`](docs) | wire formats, path to production, demo script, brand files |

**Stack:** TypeScript, Next.js 15, React 19, Tailwind 4, Hono, Vitest, Biome · Rust, Axum,
`concordium-rust-sdk`, `concordium-std` · pnpm workspaces, Cargo workspaces.

<div align="center">
<img src="docs/screenshots/dashboard.png" alt="The principal's dashboard: allowance, limits and refused attempts" width="100%">
</div>

## Getting started

**Prerequisites:** Node 22+, pnpm, and for the Rust services a stable Rust toolchain.

### Mock backend (fastest)

```bash
pnpm install
pnpm e2e --mock        # the whole demo in one process: 21 checks
```

```bash
pnpm dev:mock          # mock Guardian :4001, mock facilitator :4002, merchants :4010
pnpm dev:dashboard     # website on :3000, dashboard at /dashboard (PORT=3100 for another port)
```

The mock ([`packages/cordon-sdk/src/mock.ts`](packages/cordon-sdk/src/mock.ts)) applies the
mandate's rules in the contract's order and signs with real Ed25519 keys, but nothing it reports
is on a chain: the dashboard says so in its header, and no mock answer carries an explorer link.

### Rust services on a simulated chain

```bash
cargo run -p cordon-cli -- dev   # Guardian :4001 + facilitator :4002
pnpm dev:merchants               # merchants :4010
pnpm e2e                         # the same 21 checks against the Rust services
```

`cordon dev` runs the real services on an in-memory Concordium: the compiled mandate and CIS-4
contracts, real signatures, the account's key threshold, real zero-knowledge presentations. The
dashboard and the e2e script work against it unchanged.

### Concordium testnet

Copy `.env.example` to `.env`, put the wallet exports under `secrets/` (gitignored), then deploy
the contracts, set up the lock account and register agents and merchants. The step-by-step guide
is in [backend/README.md](backend/README.md#on-testnet).

## Connect an agent

Add Cordon to any MCP client (Claude Code, Cursor, LangGraph):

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

| Tool | What it does |
| --- | --- |
| `cordon_get_mandate` | what is left, the limits per payment and per day, the consent threshold, sub-mandates |
| `cordon_verify_merchant` | checks a merchant against the Agent Registry: badge, Agent Card, registered wallet |
| `cordon_pay_x402` | buys an x402 resource: proves what the merchant asks, signs with `k2`, gets the co-signature |
| `cordon_sub_delegate` | gives another agent a share of this mandate's budget, within its own limits |
| `cordon_request_consent` | asks the principal to approve one purchase above the automatic limit |
| `cordon_get_audit_proof` | fetches one decision from the audit log with its Merkle inclusion proof, and checks it |

On the live network set `DEMO_AGENT_K2_PRIVKEY_HEX` instead of `CORDON_MANDATE_ID`, and
`CORDON_AGENT_KEYS` to the key exports of the agents that sub-delegate and receive
(`secrets/orchestrator.export,secrets/subagent-sol.export`).

## Testing

```bash
pnpm check                      # Biome lint, TypeScript types, Vitest
cargo test --workspace          # Rust unit tests, SDK test vectors, Guardian e2e
(cd contracts && cargo test)    # the mandate contract
pnpm e2e --mock                 # the 21-check demo, in process
```

The Rust transaction encoder is checked byte for byte against the SDK's
[test vector](packages/cordon-sdk/test/fixtures/payment-vector.json): canonical JSON, request
hash, sign digest, signature.

<details>
<summary><b>The 21 checks of the end-to-end demo</b></summary>

| # | Scenario | Expected |
| --- | --- | --- |
| 1 | Lock account balance | 50.00 EUDemo, 0 CCD |
| 2 | Dataset from Merchant A, 2.00 | paid |
| 3 | Wine from Merchant B, 12.00, buyer over 18 and in the EU | paid, proven by the agent alone |
| 4 | The same presentation replayed on another order | `INVALID_CHALLENGE` |
| 5 | Transfer signed with the leaked agent key alone | `THRESHOLD_NOT_MET`, refused by the network |
| 6 | Changing the account's keys with it | `FORBIDDEN_TX_TYPE` |
| 7 | Prompt injection: payee with no badge | `RecipientNotEligible` |
| 8 | Merchant whose Agent Card changed by one byte | `CARD_HASH_MISMATCH` |
| 9 | Clone of Merchant A paid at another account | `PAYTO_WALLET_MISMATCH` |
| 10 | Sub-mandate of 10.00 for the Solana sub-agent | created |
| 11 | Sub-agent buys the dataset under its own mandate | paid |
| 12 | Sub-agent buys outside its categories | `RecipientCategoryDenied` |
| 13 | Sub-agent delegates more than it has | `AttenuationViolation` |
| 14 | Purchase of 18.00, above the 15.00 threshold | `HumanConsentRequired` |
| 15 | The same purchase once approved | paid |
| 16 | Purchase above what is left of the mandate | `TotalCapExceeded` |
| 17 | Orchestrator pays after the kill switch | `MandateOrAncestorRevoked` |
| 18 | Sub-agent below it | `MandateOrAncestorRevoked` |
| 19 | Its credential proves anything after revocation | `CREDENTIAL_REVOKED` |
| 20 | Inclusion proof of the blocked attack | verifies; a forged entry does not |
| 21 | Mandate export | Protocol 11 `LockConfigV0`, 388 bytes of CBOR |

</details>

## Security model

| Signers | Who | Can do |
| --- | --- | --- |
| `k2` alone | the agent, or whoever copied its key | nothing: the network refuses one signature |
| `k3` alone | Cordon's Guardian | nothing: Cordon cannot move the money on its own either |
| `k2 + k3` | agent and Guardian | one stablecoin transfer to a verified merchant, inside the mandate |
| `k0 + k1` | the principal | anything, including withdrawing the whole balance |

**Known limits.** The Guardian has to be online for the agent to pay; if it is down or
compromised, the principal's two keys still withdraw everything. The limits fail only if the
agent's key and the Guardian's key are taken together. In the hackathon build `k3` and the
sponsor key are files on the server; production custody (MPC or HSM signers, hardware-backed
agent keys) is described in [docs/PATH_TO_PRODUCTION.md](docs/PATH_TO_PRODUCTION.md).

## Roadmap

| Milestone | When | Scope |
| --- | --- | --- |
| M1 | Hackathon | end to end on testnet: contracts, Guardian, facilitator, MCP server, dashboard, lock export |
| M2 | Q1 2027 | mainnet pilot with 3–5 merchants and a regulated euro PLT; MPC custody; official agent identity provider |
| M3 | Q1–Q2 2027 | native protocol-level locks, simple then enhanced; one limit per person across all their agents |
| M4 | Q2 2027 | the `cordonMandate` x402 extension proposed as a standard; plugins for common agent frameworks |

## cordon-mandate v1

The demo's Agent Cards carry an A2A extension with the URI
`https://github.com/nightloom-dev/Cordon#cordon-mandate-v1`, next to the Verified by Concordium
badge. For an agent it says the agent spends under a Cordon mandate. For a merchant it says which
scope bit a purchase falls under and which statements about the buyer it requires. A merchant
repeats the same in `extra.cordonMandate` of its x402 requirement; the format is in
[docs/WIRE.md](docs/WIRE.md).

## Documentation

- [docs/WIRE.md](docs/WIRE.md): wire formats and the test vector
- [docs/PATH_TO_PRODUCTION.md](docs/PATH_TO_PRODUCTION.md): who stands behind it, who holds the keys, what the user sees
- [docs/DEMO_SCRIPT.md](docs/DEMO_SCRIPT.md): the three-minute demo, second by second
- [backend/README.md](backend/README.md): Rust crates, simulated chain, testnet deployment
- [TECH_SPEC.md](TECH_SPEC.md) and [PROJECT_SPEC.md](PROJECT_SPEC.md): full specifications

## License

[MPL-2.0](https://www.mozilla.org/MPL/2.0/), as declared in the Cargo manifests. The vendored
CIS-4 registry in [`contracts/credential-registry`](contracts/credential-registry) keeps its own
[license](contracts/credential-registry/LICENSE).
