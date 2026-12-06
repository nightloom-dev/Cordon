# Path to production

What the hackathon build is, what a production Cordon is, and how one becomes the other.
Dates of Concordium features are taken from Concordium's public roadmap as we read it in
December 2026; they are Concordium's to keep, not ours.

## The three questions

### Who stands behind the product?

- **The operator** is a European legal entity with a Concordium company identity and an LEI.
  It runs the Guardian and the facilitator and answers for them.
- **Merchants and corporate customers** are verified the same way: a company identity, an
  LEI, and their domain bound to their account once Concordium's domain verification is
  available, so a cloned site cannot pass for the merchant it copies.
- **Principals** are identified by a Concordium identity provider. Cordon stores no personal
  data: it sees proofs of statements (over 18, EU resident, not sanctioned), never the
  documents behind them. In a fraud investigation the lawful route to a person is
  Concordium's own, through the identity provider and the privacy guardians.

### Who holds the keys?

| Key | Hackathon build | Production |
| --- | --- | --- |
| `k0`, principal | browser wallet on testnet | a self-custodial wallet with passkeys (Tether WDK for Concordium) |
| `k1`, recovery | generated at setup | an encrypted recovery kit or a hardware key, offline |
| `k2`, agent | an environment variable, published as a QR code in the demo | the agent's own signer: a hardware-backed key or the operator's KMS |
| `k3`, Guardian | a key file on the server | an MPC or HSM signer whose policy engine repeats the Guardian's rule: one kind of transaction, within limits |
| sponsor | a key file on the server | the same custody as `k3`, with a balance alarm |
| credential issuer | the Guardian's key | a dedicated HSM, replaced by Concordium's agent identity provider when it ships |

Two properties hold in both columns. No single key moves money: the agent's key alone is
refused by the network, and the Guardian's alone as well. And the principal never depends on
the operator: `k0 + k1` withdraw the whole balance if the Guardian is down or compromised.

### What does the user see?

An allowance in euros, set out as a rating plate: a budget, a limit per purchase and per day,
the amount above which the agent has to ask, the kinds of things it may buy, a list of what it
bought and what was refused, a notification to approve a large purchase, and one guarded button
that stops an agent and every agent below it. No network currency, no fees, no seed phrase: fees
are sponsored and the account holds only the stablecoin. The audit log exports as evidence for
record-keeping duties under the EU AI Act (Article 12).

## From this build to production

| Step | What changes |
| --- | --- |
| Testnet run | the Rust Guardian, facilitator and contracts replace the mock; every check of `scripts/e2e-demo.ts` runs on chain |
| Custody | key files become MPC or HSM signers; the agent's key moves to a hardware-backed signer |
| Sub-agents | a sub-agent's payments get their own on-chain signer (see the open question in `WIRE.md`) |
| Reservations | approved payments that never settle are held against the limits until they expire |
| Consent | approvals are signed by the principal's wallet as contract transactions, with expiry |
| Mainnet pilot | a handful of real merchants, a regulated euro PLT instead of the demo token |

## Following Concordium's roadmap

Cordon is built so that each planned protocol feature replaces a part of it, without the
agents or merchants changing anything.

| Concordium feature | What Cordon uses today | What changes when it ships |
| --- | --- | --- |
| Agent identity provider | its own CIS-4 delegation credential | the issuer becomes the official one |
| Human consent request | a consent record in the mandate contract, anchored with `register_data` | the protocol's own consent request |
| Domain verification | the Agent Card's URL and hash | the merchant's domain is verified natively |
| Protocol-level locks, simple (Protocol 11) | a four-key account with threshold two | a `LockCreate` replaces the account keys; `cordon migrate --pll` exports the lock today |
| Protocol-level locks, enhanced | the Guardian simulating the contract's `check_draw` | `check_draw` becomes the lock's on-chain predicate and the Guardian's signature is no longer needed |

## Business model

- A fee of 0.3 to 0.5 percent on sponsored stablecoin payments, below card acquiring and
  without chargebacks.
- A subscription for corporate fleets: mandates, sub-mandates and the audit vault.

## Milestones

| Milestone | Scope |
| --- | --- |
| M1, hackathon | end-to-end on testnet: contracts, Guardian, facilitator, MCP server, dashboard, lock export |
| M2, Q1 2027 | mainnet pilot with three to five merchants; MPC custody; the official agent identity provider |
| M3, Q1 to Q2 2027 | native protocol-level locks, simple then enhanced; one limit per person across all their agents |
| M4, Q2 2027 | the `cordonMandate` x402 extension proposed as a standard; plugins for the common agent frameworks |
