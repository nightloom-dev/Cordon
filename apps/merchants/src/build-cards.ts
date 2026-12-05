/**
 * Writes the Agent Cards into `cards/` from `registry.json`, and prints what to register:
 * each card's URL and the SHA-256 the registry has to hold for it.
 */
import { createHash } from "node:crypto";
import { writeFileSync } from "node:fs";
import { hostedCard, registeredCard } from "./cards.ts";
import { cardUrl, loadRegistry, SLUGS } from "./registry.ts";

const registry = loadRegistry();
for (const slug of SLUGS) {
  writeFileSync(new URL(`../cards/${slug}.json`, import.meta.url), hostedCard(registry, slug));
  const hash = createHash("sha256").update(registeredCard(registry, slug)).digest("hex");
  console.log(`${hash}  ${cardUrl(registry, slug)}`);
}
