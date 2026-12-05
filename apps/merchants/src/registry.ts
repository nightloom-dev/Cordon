/**
 * Who the demo's agents and merchants are: `registry.json`, the public identities they are
 * registered under in the Agent Registry (CIS-8004), and what follows from them.
 *
 * The file holds development values until the agents are registered on testnet. After that
 * it holds the registry's token ids and the accounts' addresses, and `pnpm cards` rebuilds
 * the Agent Cards from it.
 */
import { readFileSync } from "node:fs";
import { ContractAddress, tokenAddressToBase58 } from "@concordium/web-sdk";
import type { RegistryEntry } from "@cordon/sdk/mock";

export const SLUGS = [
  "orchestrator",
  "subagent-sol",
  "merchant-a",
  "merchant-b",
  "rogue-tampered",
  "rogue-sybil",
] as const;
export type Slug = (typeof SLUGS)[number];

export interface AgentIdentity {
  /** The agent's token in the Agent Registry. */
  readonly tokenId: number;
  /** The account that owns the token. */
  readonly owner: string;
  /** `agentWallet`: where the agent is paid, or what it pays from. */
  readonly wallet: string;
}

export interface Registry {
  /** Where this server is reached from outside: the cards' URLs start with it. */
  readonly origin: string;
  /** CAIP-2. */
  readonly network: string;
  /** Contract addresses as `index,subindex`. */
  readonly contracts: { readonly cis8004: string; readonly cis8: string };
  readonly agents: Readonly<Record<Slug, AgentIdentity>>;
  /** An account with no badge: where the rogue endpoints ask to be paid. */
  readonly attacker: string;
}

export function loadRegistry(): Registry {
  return JSON.parse(readFileSync(new URL("../registry.json", import.meta.url), "utf8"));
}

/** An agent's badge: its token's address, a `u64` id in little-endian under the registry. */
export function badgeOf(registry: Registry, slug: Slug): string {
  const [index, subindex] = registry.contracts.cis8004.split(",").map(Number);
  const id = new Uint8Array(8);
  new DataView(id.buffer).setBigUint64(0, BigInt(registry.agents[slug].tokenId), true);
  return tokenAddressToBase58({
    contract: ContractAddress.create(index ?? 0, subindex ?? 0),
    id: Buffer.from(id).toString("hex"),
  });
}

export function cardUrl(registry: Registry, slug: Slug): string {
  return `${registry.origin}/.well-known/cards/${slug}.json`;
}

/** The card as it is served: the file's bytes, untouched. */
export function servedCard(slug: Slug): Uint8Array {
  return readFileSync(new URL(`../cards/${slug}.json`, import.meta.url));
}

/** What the mock backend's registry holds: the merchants a mandate can pay. */
export async function registryEntries(
  registry: Registry,
  registered: (slug: Slug) => string,
): Promise<RegistryEntry[]> {
  const names = {
    "merchant-a": "Verified Data Desk",
    "merchant-b": "VinoVeritas EU",
    "rogue-tampered": "Tampered Goods",
  } as const;
  return Promise.all(
    (Object.keys(names) as (keyof typeof names)[]).map(async (slug) => ({
      tokenId: registry.agents[slug].tokenId,
      badge: badgeOf(registry, slug),
      name: names[slug],
      wallet: registry.agents[slug].wallet,
      cardUrl: cardUrl(registry, slug),
      cardSha256: Buffer.from(
        await crypto.subtle.digest("SHA-256", new TextEncoder().encode(registered(slug))),
      ).toString("hex"),
      active: true,
    })),
  );
}
