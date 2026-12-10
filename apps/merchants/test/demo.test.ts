/**
 * The demo end to end on the mock backend, in one process: the merchants, the SDK's payment
 * flow and the mock's decisions together. `scripts/e2e-demo.ts` is the same run from a shell.
 */
import { createHash } from "node:crypto";
import { expect, it } from "vitest";
import { runDemo } from "../../../scripts/e2e-demo.ts";
import { mockStack } from "../../../scripts/stack.ts";
import { hostedCard, registeredCard, SLUGS, servedCard } from "../src/index.ts";

it("passes every check of the demo", async () => {
  const stack = await mockStack();
  const checks = await runDemo({
    guardian: stack.guardian,
    merchantsUrl: stack.registry.origin,
    fetch: stack.fetch,
    nonce: (account) => stack.guardian.mockNonce(account),
    attacker: stack.registry.attacker,
    subAgentTokenId: stack.registry.agents["subagent-sol"].tokenId,
    log: () => undefined,
  });
  expect(checks.filter((check) => !check.ok)).toEqual([]);
  expect(checks.length).toBeGreaterThanOrEqual(21);
});

it("serves each card byte for byte as `registry.json` describes it", async () => {
  const { registry, merchants } = await mockStack();
  for (const slug of SLUGS) {
    const response = await merchants.request(`/.well-known/cards/${slug}.json`);
    const bytes = new Uint8Array(await response.arrayBuffer());
    expect(response.headers.get("cache-control")).toBe("no-transform");
    expect(Buffer.from(bytes).equals(Buffer.from(servedCard(slug)))).toBe(true);
    // Stale cards would be served under hashes nobody registered: `pnpm cards` rebuilds them.
    expect(new TextDecoder().decode(bytes)).toBe(hostedCard(registry, slug));
    const same =
      createHash("sha256").update(bytes).digest("hex") ===
      createHash("sha256").update(registeredCard(registry, slug)).digest("hex");
    expect(same).toBe(slug !== "rogue-tampered");
  }
});

it("asks again when a payment answers no open requirement", async () => {
  const { merchants } = await mockStack();
  const header = Buffer.from(JSON.stringify({ x402Version: 2, accepted: { extra: {} } })).toString(
    "base64",
  );
  const response = await merchants.request("/merchant-a/dataset", {
    headers: { "PAYMENT-SIGNATURE": header },
  });
  expect(response.status).toBe(402);
  expect(((await response.json()) as { error: string }).error).toMatch(/no requirement/);
});

it("sells the same under /demo at a hundredth, and lets a page in a browser read it", async () => {
  const { merchants } = await mockStack();
  const asked = async (path: string) => {
    const response = await merchants.request(path, {
      headers: { origin: "https://dashboard.example" },
    });
    expect(response.status).toBe(402);
    expect(response.headers.get("access-control-allow-origin")).toBe("*");
    return ((await response.json()) as { accepts: { amount: string }[] }).accepts[0]?.amount;
  };
  expect(await asked("/merchant-a/dataset")).toBe("2000000");
  expect(await asked("/demo/merchant-a/dataset")).toBe("20000");
});
