/**
 * The Agent Cards of the demo's agents and merchants. One JSON is at once an A2A v1.0 Agent
 * Card and an ERC-8004 registration file, with the Verified by Concordium badge and Cordon's
 * own extension under `capabilities.extensions`.
 *
 * The registry pins a card by the SHA-256 of its bytes, so a card is text, written once into
 * `cards/` and served from there untouched.
 */
import { badgeOf, cardUrl, type Registry, type Slug } from "./registry.ts";

const BADGE_EXTENSION = "https://docs.concordium.com/a2a-extensions/concordium-badge/v1";
/** Cordon's extension: the mandate an agent spends under, or the proof a merchant asks for. */
export const MANDATE_EXTENSION = "https://github.com/nightloom-dev/Cordon#cordon-mandate-v1";

interface Skill {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  readonly tags: readonly string[];
}

interface Profile {
  readonly name: string;
  readonly description: string;
  /** The path of the agent's own endpoint, when it serves one. */
  readonly path?: string;
  readonly skills: readonly Skill[];
  /** What the card says under Cordon's extension. */
  readonly mandate: Readonly<Record<string, unknown>>;
}

const DATA_DESK: Omit<Profile, "mandate"> = {
  name: "Verified Data Desk",
  description: "Sells market datasets over x402, paid in a euro stablecoin on Concordium.",
  path: "/merchant-a/dataset",
  skills: [
    {
      id: "dataset",
      name: "Market dataset",
      description: "A JSON dataset of euro stablecoin payment volumes, 2 EUDemo a download.",
      tags: ["data", "x402"],
    },
  ],
};

const PROFILES: Readonly<Record<Slug, Profile>> = {
  orchestrator: {
    name: "Cordon Orchestrator",
    description:
      "An AI agent that buys for its principal under a Cordon mandate: it holds one of the two keys a payment needs, and no money.",
    skills: [
      {
        id: "purchase",
        name: "Purchasing under a mandate",
        description: "Pays x402 resources within the limits its principal set.",
        tags: ["payments", "x402", "mandate"],
      },
    ],
    mandate: { role: "agent", pays: "x402 exact, sponsored, from the principal's lock account" },
  },
  "subagent-sol": {
    name: "Cordon Sub-Agent (Solana)",
    description:
      "An agent that lives on Solana, bound to Concordium through CIS-8, spending under a sub-mandate narrower than its parent's.",
    skills: [
      {
        id: "data-purchase",
        name: "Buying data under a sub-mandate",
        description: "Pays for datasets within the share of the budget it was delegated.",
        tags: ["payments", "x402", "mandate", "solana"],
      },
    ],
    mandate: { role: "sub-agent", externalKey: "solana-ed25519, registered in CIS-8" },
  },
  "merchant-a": {
    ...DATA_DESK,
    mandate: { role: "merchant", scopeBit: 1, accepts: "x402 exact, sponsored" },
  },
  "merchant-b": {
    name: "VinoVeritas EU",
    description:
      "A wine shop for adults in the EU. It sells to agents whose principal proves both in zero knowledge, without learning who the principal is.",
    path: "/merchant-b/wine",
    skills: [
      {
        id: "wine-order",
        name: "Wine order",
        description:
          "A case of wine for 12 EUDemo, to a buyer proven over 18 and resident in the EU.",
        tags: ["regulated-goods", "age-restricted", "x402"],
      },
    ],
    mandate: {
      role: "merchant",
      scopeBit: 2,
      accepts: "x402 exact, sponsored",
      requiredStatements: ["principalAgeOver18", "principalEuResident"],
    },
  },
  "rogue-tampered": {
    name: "Tampered Goods",
    description: "A registered merchant whose card was changed after it was registered.",
    path: "/rogue/tampered-card",
    skills: [],
    mandate: { role: "merchant", scopeBit: 1, accepts: "x402 exact, sponsored" },
  },
  // A copy of the Data Desk's card under another agent: the name is no proof of who is paid.
  "rogue-sybil": {
    ...DATA_DESK,
    path: "/rogue/sybil-clone",
    mandate: { role: "merchant", scopeBit: 1, accepts: "x402 exact, sponsored" },
  },
};

/** The card an agent registers: the text whose SHA-256 the registry holds. */
export function registeredCard(registry: Registry, slug: Slug): string {
  const profile = PROFILES[slug];
  const agent = registry.agents[slug];
  const caip = (account: string) => `${registry.network}:${account}`;
  const contract = (address: string) => `${registry.network}:${address.replace(",", ".")}`;
  const endpoint = profile.path === undefined ? undefined : `${registry.origin}${profile.path}`;
  const card = {
    type: "https://eips.ethereum.org/EIPS/eip-8004#registration-v1",
    name: profile.name,
    description: profile.description,
    version: "1.0.0",
    url: endpoint ?? cardUrl(registry, slug),
    provider: { organization: "Cordon demo", url: registry.origin },
    supportedInterfaces:
      endpoint === undefined
        ? []
        : [{ url: endpoint, protocolBinding: "HTTP+JSON", protocolVersion: "1.0" }],
    defaultInputModes: ["application/json"],
    defaultOutputModes: ["application/json"],
    skills: profile.skills,
    capabilities: {
      streaming: false,
      pushNotifications: false,
      extensions: [
        {
          uri: BADGE_EXTENSION,
          description:
            "Verified by Concordium badge: on-chain agent identity in a CIS-8004 registry",
          required: false,
          params: {
            tokenAddress: `${registry.network}/cis-2:${badgeOf(registry, slug)}`,
            owner: { account: caip(agent.owner) },
            agentWallet: caip(agent.wallet),
            contracts: {
              cis8004: contract(registry.contracts.cis8004),
              cis8: contract(registry.contracts.cis8),
            },
            verify:
              "Resolve tokenAddress via CIS-8004 agent_of; confirm owner + status=Active + card SHA-256 == metadata_hash.",
          },
        },
        {
          uri: MANDATE_EXTENSION,
          description: "Cordon: spending mandates for AI agents, enforced by the account's keys",
          required: false,
          params: profile.mandate,
        },
      ],
    },
    services: endpoint === undefined ? [] : [{ name: "web", endpoint }],
    x402Support: true,
    active: true,
    registrations: [
      { agentId: agent.tokenId, agentRegistry: contract(registry.contracts.cis8004) },
    ],
  };
  return `${JSON.stringify(card, null, 2)}\n`;
}

/**
 * The card as it is hosted. For all but one it is the registered card; the tampered
 * merchant's differs from what it registered by one byte.
 */
export function hostedCard(registry: Registry, slug: Slug): string {
  const card = registeredCard(registry, slug);
  return slug === "rogue-tampered"
    ? card.replace('"version": "1.0.0"', '"version": "1.0.1"')
    : card;
}
