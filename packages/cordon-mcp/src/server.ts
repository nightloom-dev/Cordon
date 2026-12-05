/** The MCP server: Cordon's six tools, for Claude Code, Cursor, LangGraph or any MCP client. */
import { CordonApiError } from "@cordon/sdk";
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";
import {
  getAuditProof,
  getMandate,
  payX402Tool,
  requestConsent,
  subDelegate,
  type ToolContext,
  verifyMerchant,
} from "./tools.ts";

const units = z.string().regex(/^\d+$/, "atomic units as a decimal string: 12000000 is 12.00");

export function createServer(context: ToolContext): McpServer {
  const server = new McpServer({ name: "cordon-mcp", version: "0.1.0" });

  /** A tool's answer as JSON text; a service's refusal is an answer, not a crash. */
  const answer = async (work: Promise<unknown>) => {
    try {
      return { content: [{ type: "text" as const, text: JSON.stringify(await work, null, 2) }] };
    } catch (error) {
      const text =
        error instanceof CordonApiError
          ? JSON.stringify({ error: error.message, details: error.body })
          : JSON.stringify({ error: error instanceof Error ? error.message : String(error) });
      return { content: [{ type: "text" as const, text }], isError: true };
    }
  };

  server.registerTool(
    "cordon_get_mandate",
    {
      description:
        "Read a spending mandate: what is left, the limits per payment and per day, the amount above which a person must approve, its status, and its sub-mandates.",
      inputSchema: { mandateId: z.number().int().positive() },
    },
    (input) => answer(getMandate(context, input)),
  );

  server.registerTool(
    "cordon_verify_merchant",
    {
      description:
        "Check a merchant against the Concordium Agent Registry before paying: its badge is active, its Agent Card is the one it registered, and the account it asks to be paid at is its registered wallet. Takes a badge, or the URL of a paid resource.",
      inputSchema: { badgeOrUrl: z.string().min(1) },
    },
    (input) => answer(verifyMerchant(context, input)),
  );

  server.registerTool(
    "cordon_pay_x402",
    {
      description:
        "Buy an x402 resource under a mandate. Requests the URL, proves what the merchant asks about the principal (age, residence) without a person, signs the payment with the agent's key, gets the Guardian's co-signature, and returns the resource. A refusal comes back with its code; HumanConsentRequired comes with an intentHash for the principal to approve.",
      inputSchema: {
        url: z.string().url(),
        method: z.enum(["GET", "POST"]).optional(),
        body: z.unknown().optional(),
        mandateId: z.number().int().positive(),
      },
    },
    (input) => answer(payX402Tool(context, input)),
  );

  server.registerTool(
    "cordon_sub_delegate",
    {
      description:
        "Give another agent a sub-mandate: a share of this mandate's budget, never wider than the mandate itself. Amounts are atomic units; scopeMask is a bit mask (1 data, 2 regulated goods, 4 compute).",
      inputSchema: {
        parentMandateId: z.number().int().positive(),
        childAgentTokenId: z.number().int().nonnegative(),
        childAgentAccount: z.string(),
        totalCap: units,
        maxPerTx: units,
        scopeMask: z.number().int().nonnegative(),
        expiryIso: z.string().datetime(),
        label: z.string().optional(),
      },
    },
    (input) => answer(subDelegate(context, input)),
  );

  server.registerTool(
    "cordon_request_consent",
    {
      description:
        "Ask the principal to approve one purchase above the mandate's automatic limit. Parks the request and returns its intentHash; pay again once it is approved.",
      inputSchema: {
        mandateId: z.number().int().positive(),
        url: z.string().url(),
        amount: units,
        reason: z.string().min(1),
      },
    },
    (input) => answer(requestConsent(context, input)),
  );

  server.registerTool(
    "cordon_get_audit_proof",
    {
      description:
        "Fetch one decision from the audit log (allowed or denied) with its Merkle inclusion proof, and check the proof.",
      inputSchema: { seq: z.number().int().positive() },
    },
    (input) => answer(getAuditProof(context, input)),
  );

  return server;
}
