#!/usr/bin/env -S npx tsx
/**
 * `cordon-mcp` over stdio. The environment names the Guardian (`GUARDIAN_URL`) and holds the
 * agent's key (`DEMO_AGENT_K2_PRIVKEY_HEX`); on the mock backend the key may be left out, and
 * `CORDON_MANDATE_ID` names the mandate whose demo key to use. On the live network
 * `CORDON_AGENT_KEYS` lists the agents' account key exports (comma-separated paths): an agent
 * that sub-delegates signs `sub_delegate` with its own account.
 */
import { readFileSync } from "node:fs";
import { GuardianClient } from "@cordon/sdk";
import { mandateCaller, nonceFor, readKeyExport } from "@cordon/sdk/node";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { createServer } from "./server.ts";

const env = process.env;
const guardian = new GuardianClient({ baseUrl: env["GUARDIAN_URL"] ?? "http://localhost:4001" });
let agentKeyHex = env["DEMO_AGENT_K2_PRIVKEY_HEX"] ?? "";
if (agentKeyHex === "" && env["CORDON_MANDATE_ID"] !== undefined) {
  // The mock backend publishes its agents' keys: that is the leaked-key demo.
  agentKeyHex =
    (await guardian.mandate(Number(env["CORDON_MANDATE_ID"]))).leakedKeyDemo?.privKeyHex ?? "";
}
if (agentKeyHex === "") {
  console.error("cordon-mcp: set DEMO_AGENT_K2_PRIVKEY_HEX, the agent's key");
  process.exit(1);
}

const server = createServer({
  guardian,
  agentKeyHex,
  nonce: await nonceFor(guardian, env["CCD_GRPC_ENDPOINT"]),
  registryUrl: (env["CCD_REGISTRY_MCP_URL"] ?? "https://agent-registry-mcp.concordium.com").replace(
    /\/mcp\/?$/,
    "",
  ),
  decimals: Number(env["CCD_PLT_DECIMALS"] ?? 6),
  agentKeys: new Map(
    (env["CORDON_AGENT_KEYS"] ?? "")
      .split(",")
      .map((path) => path.trim())
      .filter((path) => path !== "")
      .map((path) => {
        const json = readFileSync(path, "utf8");
        return [readKeyExport(json).address, json] as const;
      }),
  ),
  callMandate: mandateCaller(env["CCD_GRPC_ENDPOINT"]),
  readKeyExport,
});
await server.connect(new StdioServerTransport());
