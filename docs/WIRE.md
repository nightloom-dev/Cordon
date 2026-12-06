# Cordon wire formats

What travels between the agent, the merchants, the Guardian (`:4001`) and the facilitator
(`:4002`). The TypeScript side (`packages/cordon-sdk`) implements exactly this, and
`packages/cordon-sdk/test/fixtures/payment-vector.json` is a vector any other implementation
can check itself against: a requirement, its canonical JSON and hash, a payment signed by a
public test key, and the digest that was signed.

Where this page and `TECH_SPEC.md` section 3.4 differ, the difference is listed under
[Differences from TECH_SPEC](#differences-from-tech_spec) with the reason. Those points are
proposals until both sides of the team agree on them.

## The payment

One transfer of a protocol-level token (PLT) from the lock account, in a sponsored (version 1)
account transaction:

- sender: the lock account, `numSignatures: 2`;
- sponsor: the facilitator's account (`extra.feePayer` of the requirement), `numSignatures: 1`;
- payload: `TokenUpdate` with exactly one `transfer` operation;
- memo: CBOR, a map with integer keys.

```text
{ 0: 1,            version
  1: mandateId,    unsigned integer
  2: reqHash,      32 bytes: SHA-256 of the requirement's canonical JSON
  3: decisionId }  32 bytes: chosen by the payer, recorded by the Guardian
```

The agent signs with key index 2 of credential 0. The Guardian adds key index 3. The
facilitator signs as sponsor and submits.

### `signedTransaction`

The JSON is `Transaction.toJSON` of `@concordium/web-sdk` 12, the form the official x402
scheme for Concordium (`@x402/concordium`) carries:

```json
{
  "version": 1,
  "header": {
    "sender": "<lock account>",
    "nonce": 7,
    "expiry": 1796574120,
    "executionEnergyAmount": 400,
    "numSignatures": 2,
    "sponsor": { "account": "<facilitator account>", "numSignatures": 1 }
  },
  "payload": {
    "type": "tokenUpdate",
    "tokenId": "EUDemo",
    "operations": "<CBOR of the operations, hex>"
  },
  "signatures": {
    "sender": { "0": { "2": "<agent signature, hex>", "3": "<Guardian signature, hex>" } }
  }
}
```

Every signer signs the same 32 bytes: SHA-256 over the serialized header and payload
(`AccountTransactionV1.signDigest`). `operations` is carried as the bytes that were signed, so
nobody re-encodes CBOR to recover the digest.

## The requirement (HTTP 402)

A merchant answers an unpaid request with `402`, the body below, and the same JSON in base64
in the `PAYMENT-REQUIRED` header.

```json
{
  "x402Version": 2,
  "accepts": [
    {
      "scheme": "exact",
      "network": "ccd:4221332d34e1694168c2a0c0b3fd0f27",
      "amount": "12000000",
      "asset": "EUDemo",
      "payTo": "<merchant's registered wallet>",
      "maxTimeoutSeconds": 60,
      "extra": {
        "feePayer": "<facilitator account>",
        "cordonMandate": {
          "merchantBadge": "<token address in the Agent Registry>",
          "merchantTokenId": 1822,
          "scopeBit": 2,
          "challengeNonce": "<32 hex characters, fresh for every 402>",
          "requiredStatements": [
            { "attribute": "principalAgeOver18", "eq": true },
            { "attribute": "principalEuResident", "eq": true }
          ]
        }
      }
    }
  ],
  "resource": { "url": "<the resource>", "description": "<what is sold>" }
}
```

`reqHash` is SHA-256 of the canonical JSON of the one entry of `accepts` that is paid: object
keys sorted by code unit, no whitespace, UTF-8.

## The payment header

The client repeats the request with `PAYMENT-SIGNATURE`: base64 of the JSON below. Merchants
also read `X-PAYMENT`, the name x402 version 1 used.

```json
{
  "x402Version": 2,
  "accepted": { "...": "the entry of accepts, unchanged" },
  "payload": {
    "signedTransaction": { "...": "as above, with both sender signatures" },
    "cordonProof": {
      "mandateId": 1,
      "decisionId": "<64 hex characters, the memo's>",
      "cis4HolderKey": "<64 hex characters>",
      "zkPresentation": null
    }
  }
}
```

A paid response carries `PAYMENT-RESPONSE`: base64 of the facilitator's `/settle` answer.

## The presentation challenge

A presentation of the delegation credential answers one order and no other:

```text
challenge = SHA-256("cordon:zkp:v1|" + merchantOrigin + "|" + payTo + "|" + amount + "|" + asset + "|" + challengeNonce)
```

`merchantOrigin` is the origin of the paid resource, which is also the origin of the
merchant's registered Agent Card. The Guardian takes it from the registry, the merchant from
its own configuration, so a presentation relayed through another site fails.

## Differences from TECH_SPEC

1. **`signedTransaction` is the SDK's own JSON.** TECH_SPEC shows a decoded form
   (`payload.operations` as an array, `sponsor.address`, `type: "TokenUpdate"`, no energy
   amount). That form cannot reproduce the signed digest: the header's energy amount is
   missing, and the operations would have to be re-encoded to CBOR byte for byte.
2. **Canonical JSON is defined** (sorted keys, no whitespace); TECH_SPEC names it without
   defining it.
3. **`PAYMENT-SIGNATURE` is the header sent**, as x402 version 2 names it; `X-PAYMENT` is
   still accepted.
4. **`decisionId` is chosen by the payer**, because it is inside the memo the agent signs
   before the Guardian decides. The Guardian echoes it and refuses a repeated one.
5. **`merchantOrigin` in the challenge** is taken from the registered Agent Card's URL, since
   the co-sign request carries no resource URL.
6. **The consent intent** in the mock is
   `SHA-256("cordon:intent:v1|" + mandateId + "|" + payTo + "|" + tokenId + "|" + amount)`.
   It leaves `reqHash` out: every 402 has a fresh nonce, so a consent bound to `reqHash`
   could never be used by the retry.
7. **The Guardian answers the dashboard cross-origin**, so it sends
   `Access-Control-Allow-Origin` for `:3000`.

## Open question

A sub-agent has its own key, registered in CIS-8, but a transaction of the lock account counts
only the account's own keys. The mock checks the agent's signature against the key of the
mandate being spent, which no node would do. On testnet the sub-agent's payment needs either
the orchestrator's key at index 2, with the sub-agent authenticating to the Guardian off
chain, or a lock account of its own.

The Rust Guardian takes the first: a sub-mandate's payment is signed at index 2 of the lock
account, and the Guardian accepts that key when it is the holder key of the mandate being spent
or of a mandate above it. The sub-agent's own key holds its CIS-4 credential and makes its
zero-knowledge presentations.

## Mock-only endpoints

The mock backend (`pnpm dev:mock`) adds what a wallet and the contract do on the live network:
`POST /mock/mandates`, `POST /mock/sub-delegate`, `GET /mock/nonce/:account`. Its
`GET /health` says `"mock": true`.

The Rust services on a simulated chain (`cordon dev`) answer the same three endpoints and
say `"mock": true` as well: there the Guardian plays the principal's wallet (it creates the
mandate, approves a consent and revokes) on a chain that is not Concordium. Each further root
mandate gets a Lock Account of its own, since a CIS-4 credential is bound to its holder key.

On testnet the dashboard signs the principal's calls with the Concordium Browser Wallet
(`apps/dashboard/lib/wallet.ts`): `create_mandate`, `sub_delegate`, `approve_consent` and
`revoke_branch`, each parameter in the JSON form of the contract's schema
(`packages/cordon-sdk/src/mandate.ts`; `test/fixtures/mandate-vector.json` holds the bytes the
Rust side checks). It then hands the transaction hash to `POST /api/mandates/register-local`,
`POST /api/consents/:intent/approve` or `POST /api/mandates/:id/revoke`; the Guardian waits for
finality itself. The mandate's `vaa_anchor_hash` is the principal's Verify & Access
transaction, and `consent_anchor_hash` the SHA-256 of the canonical JSON of the consent.

The audit log's Merkle tree is the one `packages/cordon-sdk/src/merkle.ts` checks: a leaf is
the entry's `entryHash`, a node `SHA-256(left || right)`, an odd node is carried up.
`GET /api/audit/:seq/proof` also returns the entry's preimage, so a verifier can recompute
`entryHash` before it walks the proof.
