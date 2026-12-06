/**
 * Writes apps/dashboard/.env.local for the testnet: the public values the principal's
 * wallet needs to create a mandate and a sub-mandate (accounts, token ids, public keys),
 * taken from .env after scripts/bootstrap-testnet.sh and from the agents' key exports.
 * Private keys are read to derive public ones and never written or printed.
 *
 *   pnpm exec tsx scripts/dashboard-env.ts
 */
import { createPrivateKey, createPublicKey } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
process.loadEnvFile(resolve(root, process.env["ENV_FILE"] ?? ".env"));
const env = (name: string): string => {
  const value = process.env[name]?.trim();
  if (!value) {
    throw new Error(`${name} is not set in .env: run scripts/bootstrap-testnet.sh first`);
  }
  return value;
};

/** The Ed25519 public key of a 32-byte secret, both hex. */
function publicKeyHex(secretHex: string): string {
  const der = Buffer.concat([
    Buffer.from("302e020100300506032b657004220420", "hex"),
    Buffer.from(secretHex, "hex"),
  ]);
  if (der.length !== 48) {
    throw new Error("a secret key must be 32 bytes of hex");
  }
  const jwk = createPublicKey(createPrivateKey({ key: der, format: "der", type: "pkcs8" })).export({
    format: "jwk",
  });
  return Buffer.from(jwk.x as string, "base64url").toString("hex");
}

/** An account's address and its first key's public half, from a wallet or genesis export. */
function exported(path: string): { address: string; verifyKey: string } {
  const json = JSON.parse(readFileSync(path, "utf8"));
  const account = json.value ?? json;
  const verifyKey = account.accountKeys?.keys?.["0"]?.keys?.["0"]?.verifyKey;
  if (typeof account.address !== "string" || typeof verifyKey !== "string") {
    throw new Error(`${path} is not an account key export`);
  }
  return { address: account.address, verifyKey };
}

const manifestPath = resolve(
  root,
  process.env["MANIFEST"] ??
    (existsSync(resolve(root, "scripts/agents.json"))
      ? "scripts/agents.json"
      : "scripts/agents.example.json"),
);
const manifest = JSON.parse(readFileSync(manifestPath, "utf8")) as {
  slug: string;
  keyPath: string;
}[];
const agent = (slug: string) => {
  const entry = manifest.find((a) => a.slug === slug);
  if (entry === undefined) {
    throw new Error(`${manifestPath} has no ${slug}`);
  }
  return exported(resolve(dirname(manifestPath), entry.keyPath));
};

const subagent = agent("subagent-sol");
const values: Record<string, string> = {
  NEXT_PUBLIC_LOCK_ACCOUNT: env("DEMO_LOCK_ACCOUNT"),
  NEXT_PUBLIC_AGENT_ACCOUNT: agent("orchestrator").address,
  NEXT_PUBLIC_AGENT_TOKEN_ID: env("DEMO_AGENT_TOKEN_ID"),
  NEXT_PUBLIC_AGENT_K2_PUBKEY: publicKeyHex(env("DEMO_AGENT_K2_PRIVKEY_HEX")),
  NEXT_PUBLIC_SUBAGENT_ACCOUNT: subagent.address,
  NEXT_PUBLIC_SUBAGENT_TOKEN_ID: env("DEMO_SUBAGENT_SOL_TOKEN_ID"),
  NEXT_PUBLIC_SUBAGENT_HOLDER_KEY: subagent.verifyKey,
  NEXT_PUBLIC_PLT_TOKEN_ID: process.env["CCD_PLT_TOKEN_ID"] ?? "EUDemo",
};
// The dashboard's other settings, as .env has them.
for (const [name, value] of Object.entries(process.env)) {
  if (name.startsWith("NEXT_PUBLIC_") && value && !(name in values)) {
    values[name] = value;
  }
}

const out = resolve(root, "apps/dashboard/.env.local");
writeFileSync(
  out,
  `# Written by scripts/dashboard-env.ts: public values only.\n${Object.entries(values)
    .map(([k, v]) => `${k}=${v}`)
    .join("\n")}\n`,
);
console.log(`${out}: ${Object.keys(values).join(", ")}`);
