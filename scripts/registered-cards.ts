/**
 * Writes the Agent Cards whose SHA-256 the Agent Registry holds (`registeredCard`) into
 * data/registered-cards/, for `cordon register-agents` (scripts/agents.example.json). They
 * are the hosted cards, but for the tampered merchant's: its hosted card differs on purpose.
 *
 *   pnpm exec tsx scripts/registered-cards.ts
 */
import { mkdirSync, writeFileSync } from "node:fs";
import { loadRegistry, registeredCard, SLUGS } from "@cordon/merchants";

const out = new URL("../data/registered-cards/", import.meta.url);
mkdirSync(out, { recursive: true });
const registry = loadRegistry();
for (const slug of SLUGS) {
  const file = new URL(`${slug}.json`, out);
  writeFileSync(file, registeredCard(registry, slug));
  console.log(file.pathname);
}
