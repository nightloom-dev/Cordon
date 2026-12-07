# Demo script

The video is at most 3:00. Everything shown runs on Concordium testnet; the mock backend is
for development and is never in the video.

## Before recording

```bash
pnpm install
# .env filled in from .env.example; Guardian, facilitator and merchants running
pnpm dev:dashboard
pnpm e2e              # every check green before the first take
```

Open: the dashboard at `/dashboard`, the site's first screen at `/` for the last shot, a terminal with Claude Code connected to `cordon-mcp`, and the lock
account's page on the explorer.

## Second by second

| Time | On screen | Said |
| --- | --- | --- |
| 0:00 to 0:15 | Dashboard, "Agents": the QR code of the agent's private key; the explorer shows the account with 50 EUDemo and 0 CCD | "This account holds fifty euros. This is the private key of the AI agent that spends them. Take it. The network itself will refuse you." |
| 0:15 to 0:40 | "Allowance": scan with the Concordium ID app, three facts proven; set 50 total, 20 a purchase, ask above 15, seven days; "Approve and issue" | "One scan proves I am an adult in the EU. I set a budget and limits. One signature, and my agent can spend fifty euros on its own and not a cent past my limits." |
| 0:40 to 1:05 | Terminal: Claude buys the dataset from Merchant A (2.00), then wine from Merchant B (12.00). Dashboard: the lock turns two keys, "Paid. 2 keys of 2."; the budget rule moves | "The agent pays on its own. The wine shop has to know its buyer is over eighteen: the agent proves it in zero knowledge, and I am not asked." |
| 1:05 to 1:20 | Dashboard: "Delegate", 10.00 to the Solana sub-agent; it buys the dataset | "It hands a Solana agent ten euros of its budget, for data only." |
| 1:20 to 1:35 | Dashboard: "Steal the money with this key", then "Take over the account". Each time the lock turns one key and the bolt stays: "Bolt held. 1 key of 2." | "Now the thief, with the real key. One signature of two: refused by the network. Change the account's keys: the co-signer signs purchases and nothing else." |
| 1:35 to 2:00 | Terminal, fast cuts: payee with no badge, merchant with an altered card, clone paid at another account, sub-agent delegating 20 of its 10 | "A prompt injection to a stranger's account. A merchant whose card changed by one byte. A clone of a real merchant. A sub-agent reaching for more than it has. All refused, all logged." |
| 2:00 to 2:20 | Terminal: premium case, 18.00, held. Dashboard: "Held for your approval", "Approve €18.00". Terminal: paid | "Eighteen euros is above my threshold, so it waits for me. One tap, and it goes through." |
| 2:20 to 2:35 | Dashboard: "Emergency kill", confirm. Terminal: orchestrator refused, sub-agent refused, wine refused | "And if something is wrong: one button. The agent, the agent below it, and its credential all stop at once." |
| 2:35 to 2:50 | "Audit": "Anchor batch now", "Verify proof" on the altered-card refusal; the anchor transaction on the explorer | "Every decision, allowed or refused, is in a log anchored on chain. This proof is checked here, in the browser." |
| 2:50 to 3:00 | Terminal: `cordon migrate --pll --mandate 1` prints the lock; cut to the site's first screen, "Spending limits that hold even when your AI agent is hacked." | "The same mandate, exported as the protocol-level lock Concordium ships next. When locks arrive, the same mandate moves onto them." |

## Links to show in the submission

1. The lock account: four keys, threshold two, EUDemo and 0 CCD.
2. The mandate contract: `create_mandate`, `sub_delegate`, `request_consent`,
   `approve_consent`, `record_draw`, `revoke_branch`, and the rejected `sub_delegate`.
3. The credential registry: `registerCredential`, `revokeCredentialOther`.
4. The Agent Registry: the agent with its wallet set to the lock account, the Solana key in
   CIS-8, Merchant A, Merchant B.
5. A sponsored payment: sender is the lock account, sponsor is the facilitator, two sender
   signatures, the mandate memo.
6. `register_data` transactions: the consent record and an audit root.

## Reproducing without a camera

`pnpm e2e` runs the same sequence and prints one line per check. `pnpm e2e --mock` runs it
with no network at all.
