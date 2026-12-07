/*
 * What the landing says, apart from how it is drawn. Every figure here is the demo's own: the
 * 21 checks of scripts/e2e-demo.ts, the tables of README.md and docs/PATH_TO_PRODUCTION.md.
 * A number that changes there changes here, and nowhere else on the page.
 */

/** The lock account's four keys, in the order of their indices. */
export const KEYS = [
  { id: "k0", holder: "You", short: "Your wallet", note: "Your wallet", yours: true },
  {
    id: "k1",
    holder: "You",
    short: "Kept offline",
    note: "Recovery key, kept offline",
    yours: true,
  },
  {
    id: "k2",
    holder: "The agent",
    short: "Key published",
    note: "Its key is published in the demo",
    yours: false,
  },
  {
    id: "k3",
    holder: "Co-signer",
    short: "Cordon",
    note: "Cordon's Guardian: signs only what your mandate allows",
    yours: false,
  },
] as const;

/** How many of the four have to turn for the bolt to leave its keep. */
export const THRESHOLD = 2;

// --- the hero: four requests put to the lock ------------------------------------------------

export interface Scenario {
  id: string;
  /** What its button says. */
  label: string;
  /** Who would press it: a thief, the agent at work, or the principal. */
  tone: "attack" | "plain" | "yours";
  /** The keys in the order they are asked, and whether each one turns. */
  asked: readonly { key: number; turns: boolean }[];
  /** The word under each key once the request has ended. */
  states: readonly [string, string, string, string];
  verdict: readonly [string, string];
  tried: string;
  answer: string;
  code: string;
  /** Where the answer comes from. */
  basis: string;
}

export const SCENARIOS: readonly [Scenario, ...Scenario[]] = [
  {
    id: "steal",
    label: "Steal with the agent's key",
    tone: "attack",
    asked: [{ key: 2, turns: true }],
    states: ["Not turned", "Not turned", "Turned", "Not asked"],
    verdict: ["Bolt held.", "1 key of 2."],
    tried:
      "A thief has the agent's private key and signs a transfer of the whole balance, €50.00, to an account of their own.",
    answer:
      "Refused by the network. The transaction carries one signature and the account needs two, so the balance does not change.",
    code: "THRESHOLD_NOT_MET",
    basis: "Check 5 of 21",
  },
  {
    id: "buy",
    label: "The agent buys a €2 dataset",
    tone: "plain",
    asked: [
      { key: 2, turns: true },
      { key: 3, turns: true },
    ],
    states: ["Not needed", "Not needed", "Turned", "Turned"],
    verdict: ["Paid.", "2 keys of 2."],
    tried: "The agent buys a dataset from Merchant A for €2.00 over x402 and signs with its key.",
    answer:
      "The co-signer finds the merchant in the Agent Registry and the purchase inside your mandate, and adds the second signature. A sponsor pays the fee.",
    code: "paid 2.00 EUDemo",
    basis: "Check 2 of 21",
  },
  {
    id: "inject",
    label: "A prompt injection pays a stranger",
    tone: "attack",
    asked: [
      { key: 2, turns: true },
      { key: 3, turns: false },
    ],
    states: ["Not turned", "Not turned", "Turned", "Refuses"],
    verdict: ["Bolt held.", "1 key of 2."],
    tried:
      "An injected instruction sends the agent to pay €15.00 to an account nobody has verified. The agent signs.",
    answer:
      "Refused by the co-signer. The payee has no Verified by Concordium badge, so the second signature is not given.",
    code: "RecipientNotEligible",
    basis: "Check 7 of 21",
  },
  {
    id: "exit",
    label: "You take everything back",
    tone: "yours",
    asked: [
      { key: 0, turns: true },
      { key: 1, turns: true },
    ],
    states: ["Turned", "Turned", "Not needed", "Not needed"],
    verdict: ["Withdrawn.", "2 keys of 2."],
    tried: "You withdraw the whole balance with your wallet key and your recovery key.",
    answer:
      "Nobody else is asked. It works with the agent stopped and with Cordon's co-signer offline.",
    code: "k0 + k1",
    basis: "The account's own rule: any two of its four keys sign",
  },
];

// --- where a limit can live -----------------------------------------------------------------

export interface Stand {
  kind: "holds" | "partly" | "moves";
  verdict: string;
  text: string;
}

export interface Approach {
  where: string;
  how: string;
  leak: Stand;
  injected: Stand;
  cost: string;
  /** The one this site is about. */
  cordon?: true;
}

export const APPROACHES: readonly Approach[] = [
  {
    where: "In the agent's own code",
    how: "A budget check in the agent, its framework or its wallet library.",
    leak: {
      kind: "moves",
      verdict: "Everything moves",
      text: "The check runs in the agent's process. Whoever copies the key signs without it.",
    },
    injected: {
      kind: "partly",
      verdict: "Depends on the process",
      text: "The limit holds while the checking code runs and the model has no way to the key around it.",
    },
    cost: "Nothing to deploy. The limit is a convention of one program, and the key is still a whole key.",
  },
  {
    where: "In an escrow contract",
    how: "The money is moved into a contract that pays out by rule.",
    leak: {
      kind: "partly",
      verdict: "Bounded by the contract",
      text: "A thief can draw what the contract's rules allow the agent, and nothing beyond them.",
    },
    injected: {
      kind: "partly",
      verdict: "Bounded by the contract",
      text: "The same bound: the contract pays whatever passes its rules.",
    },
    cost: "The money leaves your account and pools in one contract, which becomes the target. On Concordium a contract cannot hold a protocol-level token, so a PLT stablecoin cannot be kept this way.",
  },
  {
    where: "In a person",
    how: "Someone approves every payment before it goes out.",
    leak: {
      kind: "partly",
      verdict: "Depends on the approval",
      text: "It holds if the approval is a signature the account requires. If it is a prompt in an app, the key still signs alone.",
    },
    injected: {
      kind: "holds",
      verdict: "A person reads it",
      text: "Each payment is seen by a person before it is sent.",
    },
    cost: "The agent stops being autonomous: a €2 dataset waits for a person like everything else.",
  },
  {
    where: "In a gateway beside the payment",
    how: "A service checks the payee's badge or identity when the agent asks.",
    leak: {
      kind: "moves",
      verdict: "Everything moves",
      text: "The gateway answers whoever asks it. A thief with the key does not ask.",
    },
    injected: {
      kind: "partly",
      verdict: "Only if asked",
      text: "A payee that fails the check is stopped when the agent consults the gateway. The key signs either way.",
    },
    cost: "Simple to put in front of any wallet. It advises the agent and leaves the key able to move everything.",
  },
  {
    where: "In the account's keys",
    how: "Cordon. The agent's key is one of the two signatures the account needs.",
    leak: {
      kind: "holds",
      verdict: "Nothing moves on that key",
      text: "The network refuses one signature. With the key a thief can at most ask for what the agent may buy: a verified merchant, inside the mandate, until you stop the agent.",
    },
    injected: {
      kind: "holds",
      verdict: "Bounded by the mandate",
      text: "The co-signer signs only a payment to a verified merchant, of an allowed kind, within the limits. A stranger's account gets `RecipientNotEligible`.",
    },
    cost: "The co-signer has to be online for the agent to pay; if it is down, your own two keys still withdraw everything. The limits fail only if the agent's key and the co-signer's key are taken together.",
    cordon: true,
  },
];

// --- which keys do what ---------------------------------------------------------------------

export const SIGNERS = [
  {
    keys: [2],
    name: "k2 alone",
    who: "The agent, or whoever copied its key",
    can: "No transaction at all",
    why: "The network refuses a transaction with one signature.",
  },
  {
    keys: [3],
    name: "k3 alone",
    who: "Cordon's co-signer",
    can: "No transaction at all",
    why: "Cordon cannot move your money on its own either.",
  },
  {
    keys: [2, 3],
    name: "k2 + k3",
    who: "The agent and the co-signer",
    can: "One kind of transaction",
    why: "A single stablecoin transfer to a verified merchant, inside your mandate. The co-signer signs nothing else.",
  },
  {
    keys: [0, 1],
    name: "k0 + k1",
    who: "You",
    can: "Any transaction",
    why: "Your two keys withdraw the whole balance without the agent and without Cordon.",
  },
] as const;

// --- what the principal sets ----------------------------------------------------------------

/** The demo's mandate, as its rating plate reads. */
export const PLATE = [
  { label: "Total budget", value: "€50.00", note: "a euro stablecoin, EUDemo in the demo" },
  { label: "Per purchase", value: "€20.00", note: "the most one payment can be" },
  { label: "Per day", value: "€50.00", note: "counted over 24 hours" },
  { label: "Ask above", value: "€15.00", note: "you approve anything larger" },
] as const;

export const TERMS = [
  { label: "May buy", value: "Data and APIs, age-restricted goods" },
  { label: "Merchants", value: "Verified on Concordium only" },
  { label: "Valid for", value: "7 days" },
  { label: "Sub-agents", value: "A share within its own limits" },
] as const;

export const MAY = [
  "Spend up to €20.00 at a time, €50.00 a day, €50.00 in all",
  "Buy on its own up to €15.00, and ask you above that",
  "Prove that you are over 18 and live in the EU when a shop has to ask, without you there",
  "Hand a sub-agent a share of its budget: €10.00 in the demo, for data and APIs only",
] as const;

export const NEVER = [
  "Move the money with its key alone",
  "Change the keys of your account",
  "Pay an account that is not a verified merchant's registered wallet",
  "Hand another agent more than it has itself",
] as const;

export const ALWAYS = [
  "Approve a purchase above €15.00 from the dashboard",
  "Stop an agent, and every agent below it, with one button",
  "Check any decision against the audit log in your browser",
  "Withdraw everything with your own two keys",
] as const;

// --- what the demo refuses ------------------------------------------------------------------

export interface Refusal {
  /** Its number among the 21 checks, in the order the script prints them. */
  check: number;
  tried: string;
  code: string;
  note?: string;
}

export const REFUSERS: readonly {
  id: string;
  who: string;
  how: string;
  refusals: readonly Refusal[];
}[] = [
  {
    id: "network",
    who: "The network",
    how: "The account's threshold is two signatures. Concordium itself rejects a transaction that carries one.",
    refusals: [
      {
        check: 5,
        tried: "A thief with the agent's key sends a transfer signed by that key alone.",
        code: "THRESHOLD_NOT_MET",
        note: "The balance stays at €36.00.",
      },
    ],
  },
  {
    id: "cosigner",
    who: "The co-signer",
    how: "Before the Guardian adds its signature it checks the kind of transaction, the merchant in the Agent Registry and the proof the agent presents.",
    refusals: [
      {
        check: 6,
        tried: "The same thief asks for a second signature on a change of the account's keys.",
        code: "FORBIDDEN_TX_TYPE",
        note: "It signs one kind of transaction: a single stablecoin transfer.",
      },
      {
        check: 7,
        tried: "A prompt injection sends the agent to pay €15.00 to a payee with no badge.",
        code: "RecipientNotEligible",
      },
      {
        check: 8,
        tried: "A merchant changed its Agent Card after it was registered.",
        code: "CARD_HASH_MISMATCH",
        note: "The card is compared byte for byte with the registered hash.",
      },
      {
        check: 9,
        tried: "A clone of Merchant A asks to be paid at another account.",
        code: "PAYTO_WALLET_MISMATCH",
      },
      {
        check: 4,
        tried: "A proof of age made for one order is replayed on another.",
        code: "INVALID_CHALLENGE",
      },
      {
        check: 19,
        tried: "After the kill switch the agent tries to prove its principal's age to Merchant B.",
        code: "CREDENTIAL_REVOKED",
      },
    ],
  },
  {
    id: "contract",
    who: "The mandate contract",
    how: "The co-signer runs the contract's rules before it signs and passes on the contract's code. The sub-mandate of check 13 is rejected by the contract itself, on chain.",
    refusals: [
      {
        check: 12,
        tried: "The sub-agent, allowed data and APIs, tries to buy what its mandate leaves out.",
        code: "RecipientCategoryDenied",
      },
      {
        check: 13,
        tried: "The sub-agent tries to hand on €20.00 of its €10.00.",
        code: "AttenuationViolation",
      },
      {
        check: 14,
        tried: "A purchase of €18.00, above the €15.00 you set.",
        code: "HumanConsentRequired",
        note: "Held until you approve it, then paid: check 15.",
      },
      {
        check: 16,
        tried: "Wine for €12.00 with €8.00 left of the budget.",
        code: "TotalCapExceeded",
      },
      {
        check: 17,
        tried: "The orchestrator tries to pay after the kill switch.",
        code: "MandateOrAncestorRevoked",
      },
      {
        check: 18,
        tried: "So does the sub-agent below it.",
        code: "MandateOrAncestorRevoked",
      },
    ],
  },
];

/** The script's own lines, without the transaction hashes and the root: those differ by run. */
export const CHECKS = [
  "The lock account holds the money and no CCD: 50.00 EUDemo, 0 CCD",
  "Merchant A: dataset, 2.00: paid 2.00 EUDemo",
  "Merchant B: wine, 12.00, age and residence proven by the agent: paid 12.00 EUDemo",
  "A presentation replayed on another order is refused: denied: INVALID_CHALLENGE",
  "Leaked agent key: a transfer with one signature is refused: L1_NODE: THRESHOLD_NOT_MET, balance still 36.00",
  "Leaked agent key: changing the account's keys is refused: GUARDIAN_POLICY: FORBIDDEN_TX_TYPE, balance still 36.00",
  "Prompt injection: a payee with no badge: denied: RecipientNotEligible",
  "A merchant whose Agent Card changed after registration: denied: CARD_HASH_MISMATCH",
  "A clone of Merchant A paid at another account: denied: PAYTO_WALLET_MISMATCH",
  "A sub-mandate of 10.00 for the Solana sub-agent: created",
  "The sub-agent buys the dataset under its own mandate: paid 2.00 EUDemo",
  "The sub-agent may not buy what its mandate leaves out: denied: RecipientCategoryDenied",
  "The sub-agent may not delegate more than it has: AttenuationViolation",
  "A purchase of 18.00 waits for a person: denied: HumanConsentRequired",
  "The same purchase goes through once approved: paid 18.00 EUDemo",
  "A purchase above what is left of the mandate: denied: TotalCapExceeded",
  "After the kill switch the orchestrator pays nothing: denied: MandateOrAncestorRevoked",
  "Nor does the sub-agent below it: denied: MandateOrAncestorRevoked",
  "And its credential proves nothing to Merchant B: denied: CREDENTIAL_REVOKED",
  "The blocked attack's inclusion proof verifies, and a forged entry's does not: entry 7 of 15",
  "The mandate exports as a Protocol 11 lock: LockConfigV0, 388 bytes of CBOR",
] as const;

// --- one payment, and the parts of Concordium it runs on ------------------------------------

export const PAYMENT = [
  {
    who: "Agent to merchant",
    what: "The agent asks for a resource. The merchant answers 402: the price, its badge, what has to be proven about the buyer.",
  },
  {
    who: "Agent to co-signer",
    what: "The agent proves it in zero knowledge, over 18 and resident in the EU, in a presentation bound to this one order.",
  },
  {
    who: "Agent to co-signer",
    what: "The agent signs the payment with `k2` and sends it for the second signature.",
  },
  {
    who: "Co-signer",
    what: "It checks the merchant's badge, then the mandate's rules, and adds `k3` or refuses. Either answer goes into the audit log.",
  },
  {
    who: "Merchant to facilitator",
    what: "The merchant passes the payment on. A sponsor signs for the fee and the transfer settles.",
  },
] as const;

export interface Part {
  name: string;
  does: string;
  /** A file of the repository where it is done, and the name the link carries. */
  file: string;
  at: string;
}

export const PARTS: readonly { group: string; parts: readonly Part[] }[] = [
  {
    group: "Identity",
    parts: [
      {
        name: "Concordium ID, Verify and Access",
        does: "The principal is identified by a Concordium identity provider. A shop that has to ask gets a zero-knowledge proof of two statements, over 18 and resident in the EU, and no document changes hands. The request and its record are anchored in the format the Concordium ID app expects.",
        file: "backend/crates/cordon-zk/src/va.rs",
        at: "cordon-zk/va.rs",
      },
      {
        name: "CIS-4 credentials",
        does: "The agent holds a delegation credential in a CIS-4 registry and proves those statements about its principal by itself, bound to one order by a nonce. Revoking the credential is part of the kill switch.",
        file: "backend/crates/cordon-zk/src/presentation.rs",
        at: "cordon-zk/presentation.rs",
      },
    ],
  },
  {
    group: "Agent Registry",
    parts: [
      {
        name: "CIS-8004 and the Verified by Concordium badge",
        does: "Before it signs, the co-signer reads the merchant from the registry: the badge is active, the Agent Card is byte for byte the one registered, and the account to be paid is the merchant's registered wallet.",
        file: "backend/crates/cordon-core/src/badge.rs",
        at: "cordon-core/badge.rs",
      },
      {
        name: "CIS-8",
        does: "The demo's sub-agent comes from Solana. CIS-8 binds its key to its entry in the registry, so it can spend under a sub-mandate of €10.00.",
        file: "backend/crates/cordon-cli/src/registry.rs",
        at: "cordon-cli/registry.rs",
      },
    ],
  },
  {
    group: "Payments",
    parts: [
      {
        name: "x402 exact payments",
        does: "A merchant prices a resource with a 402 answer and the agent pays it with an x402 exact payment. The facilitator verifies the payment, both sender signatures included, and settles it.",
        file: "backend/crates/cordon-facilitator/src/lib.rs",
        at: "cordon-facilitator/lib.rs",
      },
      {
        name: "Protocol-level tokens",
        does: "The budget is a euro stablecoin PLT, EUDemo in the demo. A payment is a `TokenUpdate` with a single transfer, the one transaction the co-signer signs.",
        file: "backend/crates/cordon-core/src/tx.rs",
        at: "cordon-core/tx.rs",
      },
      {
        name: "Sponsored transactions",
        does: "A sponsor pays the network fee of every payment, so the lock account holds the stablecoin and 0 CCD.",
        file: "docs/WIRE.md",
        at: "docs/WIRE.md",
      },
    ],
  },
  {
    group: "Rules and record",
    parts: [
      {
        name: "Account keys and a smart contract",
        does: "One credential, four keys, a threshold of two: the network refuses a single signature. The mandate contract keeps the limits and the tree of sub-mandates, and a revocation stops every mandate below it in one write.",
        file: "contracts/cordon-mandate/src/lib.rs",
        at: "cordon-mandate/lib.rs",
      },
      {
        name: "Anchoring with register_data",
        does: "Every decision, allowed or refused, goes into a hash-chained log. Its Merkle roots and the consent records are anchored on chain, and an inclusion proof is checked in the browser.",
        file: "packages/cordon-sdk/src/merkle.ts",
        at: "cordon-sdk/merkle.ts",
      },
      {
        name: "Protocol 11 locks",
        does: "A mandate exports as a `LockConfigV0`, 388 bytes of CBOR in the demo: the lock account is the holder, the agent may send, the principal may release and cancel.",
        file: "backend/crates/cordon-core/src/p11.rs",
        at: "cordon-core/p11.rs",
      },
    ],
  },
];

// --- for developers -------------------------------------------------------------------------

/** The configuration as the README gives it, for Claude Code, Cursor or LangGraph. */
export const MCP_CONFIG = `{
  "mcpServers": {
    "cordon": {
      "command": "/path/to/Cordon/node_modules/.bin/tsx",
      "args": ["/path/to/Cordon/packages/cordon-mcp/src/main.ts"],
      "env": { "GUARDIAN_URL": "http://localhost:4001", "CORDON_MANDATE_ID": "1" }
    }
  }
}`;

export const TOOLS = [
  {
    name: "cordon_get_mandate",
    does: "What is left, the limits per payment and per day, the amount above which a person approves, the sub-mandates.",
  },
  {
    name: "cordon_verify_merchant",
    does: "Checks a merchant against the Agent Registry before paying: badge, Agent Card, registered wallet.",
  },
  {
    name: "cordon_pay_x402",
    does: "Buys an x402 resource: proves what the merchant asks, signs with the agent's key, gets the co-signature, returns the resource or the refusal's code.",
  },
  {
    name: "cordon_sub_delegate",
    does: "Gives another agent a share of this mandate's budget, within the mandate's own limits.",
  },
  {
    name: "cordon_request_consent",
    does: "Asks the principal to approve one purchase above the automatic limit.",
  },
  {
    name: "cordon_get_audit_proof",
    does: "Fetches one decision from the audit log with its Merkle inclusion proof, and checks the proof.",
  },
] as const;

export const COMMANDS = [
  { run: "pnpm install", does: "Node 22 and pnpm." },
  { run: "pnpm e2e --mock", does: "The whole demo in one process: 21 checks." },
  {
    run: "pnpm dev:mock",
    does: "Mock Guardian on :4001, mock facilitator on :4002, merchants on :4010.",
  },
  { run: "pnpm dev:dashboard", does: "This site on :3000, the dashboard at /dashboard." },
  {
    run: "cargo run -p cordon-cli -- dev",
    does: "The Rust Guardian and facilitator on a simulated chain, with the compiled contracts.",
  },
  { run: "pnpm e2e", does: "The same 21 checks against the Rust services." },
] as const;

export const TREE = [
  ["packages/cordon-sdk", "wire formats, payment transactions, proofs, typed clients"],
  ["packages/cordon-mcp", "the MCP server"],
  ["apps/merchants", "two x402 merchants, three rogue endpoints, byte-exact Agent Cards"],
  ["apps/dashboard", "this site and the principal's dashboard"],
  ["contracts", "the mandate contract and the CIS-4 credential registry (Rust, Wasm)"],
  ["backend", "the Guardian, the facilitator and the cordon operator CLI (Rust)"],
  ["scripts/e2e-demo.ts", "the whole demo as one script"],
] as const;

// --- on testnet -----------------------------------------------------------------------------

/** What each link of `SITE.testnet` shows, in the order a reader would check them. */
export const TESTNET = [
  ["lockAccount", "The lock account: four keys, a threshold of two, the stablecoin and 0 CCD"],
  ["sponsoredPayment", "A sponsored payment: two sender signatures and the mandate memo"],
  [
    "mandateContract",
    "The mandate contract and its transactions, the rejected `sub_delegate` among them",
  ],
  [
    "credentialRegistry",
    "The CIS-4 registry of delegation credentials: one registered, one revoked",
  ],
  ["agentRegistration", "The agent in the CIS-8004 registry, its wallet set to the lock account"],
  ["subAgentRegistration", "The Solana sub-agent, its key bound through CIS-8"],
  ["merchantRegistrations", "Merchant A and Merchant B in the CIS-8004 registry"],
  ["consentRecord", "The `register_data` transaction that anchors the consent record"],
  ["auditRoot", "A `register_data` transaction that anchors a root of the audit log"],
] as const;

// --- the path to production -----------------------------------------------------------------

/** Where each part of the build stands. `linked` is said instead once the testnet links are in. */
export const STATUS: readonly { part: string; state: string; linked?: string }[] = [
  {
    part: "SDK, MCP server, merchants, dashboard, end-to-end script",
    state: "Working against the mock backend. `pnpm check` is green.",
  },
  {
    part: "Mandate contract, Guardian, facilitator, operator CLI (Rust)",
    state:
      "`pnpm e2e` passes 21 of 21 against `cordon dev`, a simulated chain. `cargo test` is green.",
  },
  {
    part: "Run on Concordium testnet",
    state: "Scripts are ready. The links go on this page once the run exists.",
    linked: "Done. Each part of the run is linked above, under Proof on testnet.",
  },
];

export const CUSTODY = [
  {
    key: "k0, principal",
    now: "Browser wallet on testnet",
    later: "A self-custodial wallet with passkeys",
  },
  {
    key: "k1, recovery",
    now: "Generated at setup",
    later: "An encrypted recovery kit or a hardware key, offline",
  },
  {
    key: "k2, agent",
    now: "An environment variable, published as a QR code in the demo",
    later: "The agent's own signer: a hardware-backed key or the operator's KMS",
  },
  {
    key: "k3, Guardian",
    now: "A key file on the server",
    later: "An MPC or HSM signer whose policy engine repeats the Guardian's rule",
  },
  {
    key: "Sponsor",
    now: "A key file on the server",
    later: "The same custody as `k3`, with a balance alarm",
  },
  {
    key: "Credential issuer",
    now: "The Guardian's key",
    later: "A dedicated HSM, then Concordium's agent identity provider",
  },
] as const;

export const ROADMAP = [
  {
    feature: "Agent identity provider",
    today: "Cordon's own CIS-4 delegation credential",
    later: "The issuer becomes the official one",
  },
  {
    feature: "Human consent request",
    today: "A consent record in the mandate contract, anchored with `register_data`",
    later: "The protocol's own consent request",
  },
  {
    feature: "Domain verification",
    today: "The Agent Card's URL and hash",
    later: "The merchant's domain is verified natively",
  },
  {
    feature: "Protocol-level locks, simple",
    today: "A four-key account with a threshold of two",
    later:
      "A `LockCreate` replaces the account keys. `cordon migrate --pll` exports the lock today",
  },
  {
    feature: "Protocol-level locks, enhanced",
    today: "The Guardian running the contract's `check_draw`",
    later:
      "`check_draw` becomes the lock's on-chain predicate and the Guardian's signature is no longer needed",
  },
] as const;

export const MILESTONES = [
  {
    id: "M1",
    when: "Hackathon",
    scope:
      "End to end on testnet: contracts, Guardian, facilitator, MCP server, dashboard, lock export.",
  },
  {
    id: "M2",
    when: "Q1 2027",
    scope:
      "Mainnet pilot with three to five merchants and a regulated euro PLT. MPC custody. The official agent identity provider.",
  },
  {
    id: "M3",
    when: "Q1 to Q2 2027",
    scope:
      "Native protocol-level locks, simple then enhanced. One limit per person across all their agents.",
  },
  {
    id: "M4",
    when: "Q2 2027",
    scope:
      "The `cordonMandate` x402 extension proposed as a standard. Plugins for the common agent frameworks.",
  },
] as const;
