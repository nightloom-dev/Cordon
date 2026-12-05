/** Serves the merchants on `PORT` (4010), against the Guardian and facilitator the environment names. */
import { FacilitatorClient, GuardianClient } from "@cordon/sdk";
import { serve } from "@hono/node-server";
import { createMerchants } from "./app.ts";
import { loadRegistry } from "./registry.ts";

const port = Number(process.env["PORT"] ?? 4010);
const app = createMerchants({
  registry: loadRegistry(),
  guardian: new GuardianClient({
    baseUrl: process.env["GUARDIAN_URL"] ?? "http://localhost:4001",
  }),
  facilitator: new FacilitatorClient({
    baseUrl: process.env["FACILITATOR_URL"] ?? "http://localhost:4002",
  }),
  tokenId: process.env["CCD_PLT_TOKEN_ID"] ?? "EUDemo",
});
serve({ fetch: app.fetch, port }, () => console.log(`cordon-merchants on :${port}`));
