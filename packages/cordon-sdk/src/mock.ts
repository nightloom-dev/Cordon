/**
 * A stand-in for `cordon-guardian` (:4001) and `cordon-facilitator` (:4002), in memory, so
 * the dashboard, the merchants and the MCP server run before the Rust services exist. It
 * answers the HTTP API of TECH_SPEC.md sections 4.1 and 4.2 through {@link MockCordon.handle},
 * and applies the mandate contract's checks in the order section 3.2 gives.
 *
 * Nothing it reports is on a chain: its accounts, keys and transaction hashes are made up at
 * start, its "node" is one rule (a lock account needs two signatures), and its presentations
 * prove nothing. `GET /health` says `mock: true`, and no answer carries an explorer link.
 */
import { AccountAddress, Cbor } from "@concordium/web-sdk";
import * as ed from "@noble/ed25519";
import { merkleTree } from "./merkle.ts";
import {
  fromWire,
  KEY_INDEX,
  LOCK_THRESHOLD,
  type PaymentFacts,
  readPayment,
  signWithKey,
  toWire,
} from "./tx.ts";
import {
  type AuditAnchor,
  type AuditEntry,
  CORDON_NETWORK,
  type CosignRequest,
  type CreateMandateParams,
  type GuardianEventName,
  type LockConfigV0,
  type MandateStatus,
  type MandateView,
  type MerkleStep,
  type PaymentPayload,
  type PaymentRequirement,
  type PendingConsentView,
  type RejectCode,
  type RequiredStatement,
  type SubDelegateParams,
  X402_VERSION,
  type ZkPresentation,
} from "./types.ts";
import { canonicalJson, randomHex, requirementHash, sha256, toHex, zkChallenge } from "./wire.ts";

/** What the Agent Registry says of a merchant. */
export interface RegistryEntry {
  readonly tokenId: number;
  /** The badge: the token's address in the registry. */
  readonly badge: string;
  readonly name: string;
  /** `agentWallet`: the only account the merchant is paid at. */
  readonly wallet: string;
  readonly cardUrl: string;
  /** SHA-256 of the Agent Card as it was registered, in hex. */
  readonly cardSha256: string;
  readonly active: boolean;
}

export interface MockOptions {
  readonly registry: readonly RegistryEntry[];
  /** Reads the merchants' Agent Cards. Defaults to the global `fetch`. */
  readonly fetch?: typeof fetch;
  /** Milliseconds; the clock by default. */
  readonly now?: () => number;
  readonly tokenId?: string;
}

interface Node {
  id: number;
  parentId: number | null;
  ancestorIds: number[];
  rootPrincipal: string;
  lockAccount: string;
  agentAccount: string;
  agentTokenId: number;
  /** The agent's public key, in hex. */
  holderKey: string;
  /** Its private key when it was made here: what the leaked-key demo publishes. */
  demoKey: string | null;
  tokenId: string;
  totalCap: bigint;
  spent: bigint;
  reserved: bigint;
  maxPerTx: bigint;
  dailyLimit: bigint;
  dailySpent: bigint;
  dailyStart: number;
  consentThreshold: bigint;
  expiry: number;
  depth: number;
  scopeMask: number;
  recipients: "Any" | { readonly Limited: readonly string[] };
  requireVerified: boolean;
  status: MandateStatus;
  credentialRevoked: boolean;
  label: string | undefined;
}

interface Consent extends Omit<PendingConsentView, "approved"> {
  approved: boolean;
  used: boolean;
}

interface Decision {
  readonly mandateId: number;
  readonly amount: bigint;
  readonly digestHex: string;
  readonly expiry: number;
  settled: boolean;
}

interface Anchor extends AuditAnchor {
  readonly fromSeq: number;
  readonly toSeq: number;
  readonly proofs: readonly MerkleStep[][];
}

/** A refusal that is the answer to a request. */
class Refusal extends Error {
  constructor(
    readonly status: number,
    readonly body: Record<string, unknown>,
  ) {
    super(String(body["error"] ?? status));
  }
}

const CORS = {
  "access-control-allow-origin": "*",
  "access-control-allow-headers": "content-type",
  "access-control-allow-methods": "GET, POST, OPTIONS",
};
const DAY = 86_400_000;
const CONSENT_TTL = 10 * 60_000;
const ZK_FORMAT = "cordon-mock-presentation/v1";

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", ...CORS },
  });
}

function amount(value: unknown, name: string): bigint {
  if (typeof value !== "string" || !/^\d+$/.test(value)) {
    throw new Refusal(400, { error: `${name} is a decimal string of atomic units` });
  }
  return BigInt(value);
}

async function fakeAccount(seed: string): Promise<string> {
  return AccountAddress.fromBuffer((await sha256(`cordon-mock:${seed}`)).buffer as ArrayBuffer)
    .address;
}

async function verifies(signatureHex: string | undefined, digestHex: string, publicKeyHex: string) {
  if (signatureHex === undefined) {
    return false;
  }
  try {
    return await ed.verifyAsync(signatureHex, digestHex, publicKeyHex);
  } catch {
    return false;
  }
}

export class MockCordon {
  readonly #registry: readonly RegistryEntry[];
  readonly #fetch: typeof fetch;
  readonly #now: () => number;
  readonly #tokenId: string;
  readonly #guardianKey = toHex(ed.utils.randomPrivateKey());
  readonly #zkSecret = randomHex(32);
  #guardianPublicKey = "";
  #sponsor = "";

  readonly #nodes = new Map<number, Node>();
  readonly #balances = new Map<string, bigint>();
  readonly #nonces = new Map<string, bigint>();
  readonly #consents = new Map<string, Consent>();
  readonly #decisions = new Map<string, Decision>();
  readonly #entries: AuditEntry[] = [];
  readonly #anchors: Anchor[] = [];
  readonly #sessions = new Map<
    string,
    { readonly created: number; readonly asked: string[]; readonly vaaTxHash: string }
  >();
  readonly #listeners = new Set<(event: GuardianEventName, data: unknown) => void>();
  #queue: Promise<unknown> = Promise.resolve();

  constructor(options: MockOptions) {
    this.#registry = options.registry;
    this.#fetch = options.fetch ?? fetch;
    this.#now = options.now ?? Date.now;
    this.#tokenId = options.tokenId ?? "EUDemo";
  }

  /** The account that sponsors fees: what merchants name as `extra.feePayer`. */
  async sponsor(): Promise<string> {
    this.#sponsor ||= await fakeAccount("sponsor");
    return this.#sponsor;
  }

  /**
   * Answers one HTTP request. Requests are answered one at a time, as a ledger would order
   * them; the event stream alone is answered at once.
   */
  handle(request: Request): Promise<Response> {
    const { pathname } = new URL(request.url);
    if (request.method === "OPTIONS") {
      return Promise.resolve(new Response(null, { status: 204, headers: CORS }));
    }
    if (request.method === "GET" && pathname === "/api/events") {
      return Promise.resolve(this.#events());
    }
    const answer = this.#queue.then(() => this.#dispatch(request));
    this.#queue = answer.catch(() => undefined);
    return answer;
  }

  async #dispatch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const path = url.pathname.replace(/\/+$/, "");
    const body: unknown = request.method === "POST" ? await request.json().catch(() => ({})) : {};
    // biome-ignore lint/suspicious/noExplicitAny: each route reads the body it expects.
    const b = body as any;
    const routes: readonly [string, RegExp, (m: RegExpExecArray) => unknown][] = [
      ["GET", /^\/health$/, () => this.#health()],
      ["POST", /^\/api\/va\/session$/, () => this.#startSession(b)],
      ["GET", /^\/api\/va\/session\/([\w-]+)$/, (m) => this.#session(m[1] as string)],
      ["POST", /^\/api\/mandates\/register-local$/, () => this.#registerLocal(b)],
      ["GET", /^\/api\/mandates$/, () => this.#mandates(url.searchParams.get("principal"))],
      ["GET", /^\/api\/mandates\/(\d+)$/, (m) => this.#details(Number(m[1]))],
      ["POST", /^\/api\/cosign$/, () => this.#cosign(b)],
      ["POST", /^\/api\/zk\/prove$/, () => this.#prove(b)],
      ["POST", /^\/api\/zk\/verify$/, () => this.#verifyPresentation(b)],
      ["POST", /^\/api\/consents\/request$/, () => this.#requestConsent(b)],
      ["POST", /^\/api\/consents\/([0-9a-f]{64})\/approve$/, (m) => this.#approve(m[1] as string)],
      ["POST", /^\/api\/mandates\/(\d+)\/revoke$/, (m) => this.#revoke(Number(m[1]))],
      ["POST", /^\/api\/attack\/leaked-key$/, () => this.#attack(b)],
      ["GET", /^\/api\/audit$/, () => this.#audit(url.searchParams)],
      ["GET", /^\/api\/audit\/(\d+)\/proof$/, (m) => this.#proof(Number(m[1]))],
      ["POST", /^\/api\/audit\/anchor$/, () => this.#anchor()],
      ["GET", /^\/api\/mandates\/(\d+)\/pll-export$/, (m) => this.#export(Number(m[1]))],
      ["GET", /^\/supported$/, () => this.#supported()],
      ["POST", /^\/verify$/, () => this.#verify(b)],
      ["POST", /^\/settle$/, () => this.#settle(b)],
      ["POST", /^\/mock\/mandates$/, () => this.#create(b)],
      ["POST", /^\/mock\/sub-delegate$/, () => this.#subDelegate(b)],
      ["GET", /^\/mock\/nonce\/(\w+)$/, (m) => ({ nonce: Number(this.#nonce(m[1] as string)) })],
    ];
    try {
      for (const [method, pattern, route] of routes) {
        const match = method === request.method ? pattern.exec(path) : null;
        if (match !== null) {
          const answer = await route(match);
          return answer instanceof Response ? answer : json(200, answer);
        }
      }
      return json(404, { error: `no ${request.method} ${path}` });
    } catch (error) {
      if (error instanceof Refusal) {
        return json(error.status, error.body);
      }
      if (error instanceof TypeError || error instanceof RangeError) {
        return json(400, { error: error.message });
      }
      throw error;
    }
  }

  // --- events -------------------------------------------------------------------------------

  #emit(event: GuardianEventName, data: unknown): void {
    for (const listener of this.#listeners) {
      listener(event, data);
    }
  }

  #events(): Response {
    const encoder = new TextEncoder();
    let listener: (event: GuardianEventName, data: unknown) => void = () => undefined;
    const stream = new ReadableStream<Uint8Array>({
      start: (controller) => {
        listener = (event, data) => {
          try {
            controller.enqueue(
              encoder.encode(`event: ${event}\ndata: ${JSON.stringify(data)}\n\n`),
            );
          } catch {
            this.#listeners.delete(listener);
          }
        };
        this.#listeners.add(listener);
        controller.enqueue(encoder.encode(": connected\n\n"));
      },
      cancel: () => {
        this.#listeners.delete(listener);
      },
    });
    return new Response(stream, {
      headers: { "content-type": "text/event-stream", "cache-control": "no-cache", ...CORS },
    });
  }

  // --- mandates -----------------------------------------------------------------------------

  #node(id: number): Node {
    const node = this.#nodes.get(id);
    if (node === undefined) {
      throw new Refusal(404, { error: "MandateNotFound" });
    }
    return node;
  }

  #revoked(node: Node): boolean {
    return [node.id, ...node.ancestorIds].some((id) => this.#nodes.get(id)?.status === "Revoked");
  }

  #view(node: Node): MandateView {
    const children = [...this.#nodes.values()].filter((child) => child.parentId === node.id);
    return {
      id: node.id,
      parentId: node.parentId,
      ancestorIds: node.ancestorIds,
      rootPrincipal: node.rootPrincipal,
      lockAccount: node.lockAccount,
      agentAccount: node.agentAccount,
      agentTokenId: node.agentTokenId,
      cis4HolderKey: node.holderKey,
      allowedTokenId: node.tokenId,
      totalCap: String(node.totalCap),
      spent: String(node.spent),
      reservedToChildren: String(node.reserved),
      maxPerTx: String(node.maxPerTx),
      dailyLimit: String(node.dailyLimit),
      dailySpent: String(this.#now() - node.dailyStart >= DAY ? 0n : node.dailySpent),
      humanConsentThreshold: String(node.consentThreshold),
      expiry: new Date(node.expiry).toISOString(),
      maxDepthRemaining: node.depth,
      allowedScopeMask: node.scopeMask,
      recipients: node.recipients,
      requireVerifiedMerchant: node.requireVerified,
      status: node.status,
      effectiveRevoked: this.#revoked(node),
      available: String(node.totalCap - node.spent - node.reserved),
      pltBalance: String(this.#balances.get(node.lockAccount) ?? 0n),
      ccdBalance: "0",
      children: children.map((child) => this.#view(child)),
      ...(node.label === undefined ? {} : { label: node.label }),
    };
  }

  #details(id: number) {
    const node = this.#node(id);
    return {
      mandate: this.#view(node),
      pendingConsents: [...this.#consents.values()]
        .filter((consent) => consent.mandateId === id && !consent.used)
        .map(({ used: _used, ...consent }) => consent),
      ...(node.demoKey === null
        ? {}
        : {
            leakedKeyDemo: {
              pubKeyHex: node.holderKey,
              privKeyHex: node.demoKey,
              lockAccount: node.lockAccount,
            },
          }),
    };
  }

  #mandates(principal: string | null) {
    const roots = [...this.#nodes.values()].filter(
      (node) => node.parentId === null && (principal === null || node.rootPrincipal === principal),
    );
    return { mandates: roots.map((node) => this.#view(node)) };
  }

  async #create(params: CreateMandateParams) {
    const id = this.#nodes.size + 1;
    const demoKey = toHex(ed.utils.randomPrivateKey());
    const cap = amount(params.totalCap, "totalCap");
    const node: Node = {
      id,
      parentId: null,
      ancestorIds: [],
      rootPrincipal: params.principalAccount || (await fakeAccount("principal")),
      lockAccount: await fakeAccount(`lock:${id}`),
      agentAccount: await fakeAccount(`agent:${id}`),
      agentTokenId: 9000 + id,
      holderKey: toHex(await ed.getPublicKeyAsync(demoKey)),
      demoKey,
      tokenId: this.#tokenId,
      totalCap: cap,
      spent: 0n,
      reserved: 0n,
      maxPerTx: amount(params.maxPerTx, "maxPerTx"),
      dailyLimit: amount(params.dailyLimit, "dailyLimit"),
      dailySpent: 0n,
      dailyStart: this.#now(),
      consentThreshold: amount(params.humanConsentThreshold, "humanConsentThreshold"),
      expiry: Date.parse(params.expiry),
      depth: Number(params.maxDepth ?? 2),
      scopeMask: Number(params.allowedScopeMask),
      recipients: params.recipients ?? "Any",
      requireVerified: params.requireVerifiedMerchant !== false,
      status: "Active",
      credentialRevoked: false,
      label: params.label,
    };
    if (Number.isNaN(node.expiry)) {
      throw new Refusal(400, { error: "expiry is an ISO 8601 date" });
    }
    this.#nodes.set(id, node);
    // The lock account holds exactly what the mandate may spend, and no CCD.
    this.#balances.set(node.lockAccount, cap);
    this.#emit("mandate_updated", { mandateId: id });
    return this.#details(id);
  }

  /** The contract's `sub_delegate`: a child's terms are never wider than its parent's. */
  async #subDelegate(params: SubDelegateParams) {
    const parent = this.#node(Number(params.parentId));
    const refuse = (rejectCode: RejectCode, reason: string) => {
      this.#emit("attack_blocked", { mandateId: parent.id, layer: "CONTRACT", rejectCode, reason });
      return json(409, { ok: false, rejectCode, reason });
    };
    if (this.#revoked(parent)) {
      return refuse("MandateOrAncestorRevoked", "the parent mandate or one above it is revoked");
    }
    if (parent.depth <= 0) {
      return refuse("MaxDepthExceeded", "the parent may not delegate further");
    }
    const cap = amount(params.totalCap, "totalCap");
    const perTx = amount(params.maxPerTx, "maxPerTx");
    const daily = amount(params.dailyLimit, "dailyLimit");
    const expiry = Date.parse(params.expiry);
    const scope = Number(params.allowedScopeMask);
    const wider =
      cap > parent.totalCap - parent.spent - parent.reserved
        ? "its cap is above what the parent has left"
        : perTx > parent.maxPerTx
          ? "its limit per payment is above the parent's"
          : daily > parent.dailyLimit
            ? "its daily limit is above the parent's"
            : !(expiry <= parent.expiry)
              ? "it outlives the parent"
              : (scope & ~parent.scopeMask) !== 0
                ? "it may buy what the parent may not"
                : null;
    if (wider !== null) {
      return refuse(
        "AttenuationViolation",
        `a sub-mandate is never wider than its parent: ${wider}`,
      );
    }
    const id = this.#nodes.size + 1;
    const demoKey = params.childCis4HolderKey ? null : toHex(ed.utils.randomPrivateKey());
    this.#nodes.set(id, {
      ...parent,
      id,
      parentId: parent.id,
      ancestorIds: [...parent.ancestorIds, parent.id],
      agentAccount: params.childAgentAccount || (await fakeAccount(`agent:${id}`)),
      agentTokenId: Number(params.childAgentTokenId),
      holderKey:
        demoKey === null ? params.childCis4HolderKey : toHex(await ed.getPublicKeyAsync(demoKey)),
      demoKey,
      totalCap: cap,
      spent: 0n,
      reserved: 0n,
      maxPerTx: perTx,
      dailyLimit: daily,
      dailySpent: 0n,
      dailyStart: this.#now(),
      consentThreshold: amount(params.humanConsentThreshold, "humanConsentThreshold"),
      expiry,
      depth: parent.depth - 1,
      scopeMask: scope,
      recipients: params.recipients ?? parent.recipients,
      status: "Active",
      credentialRevoked: false,
      label: params.label,
    });
    parent.reserved += cap;
    this.#emit("mandate_updated", { mandateId: id });
    return { ok: true, ...this.#details(id) };
  }

  #registerLocal(body: { mandateId: number }) {
    return {
      mandate: this.#view(this.#node(Number(body.mandateId))),
      cis4CredentialTxHash: randomHex(32),
      consentAnchorTxHash: randomHex(32),
    };
  }

  #revoke(id: number) {
    const node = this.#node(id);
    node.status = "Revoked";
    // One write revokes the branch: every mandate below reads its ancestors. Their
    // credentials go with it, so a presentation fails too.
    for (const other of this.#nodes.values()) {
      if (other.id === id || other.ancestorIds.includes(id)) {
        other.credentialRevoked = true;
      }
    }
    const revokedAt = new Date(this.#now()).toISOString();
    this.#emit("branch_revoked", { mandateId: id, revokedAt });
    this.#emit("mandate_updated", { mandateId: id });
    return { ok: true, mandateId: id, revokedAt, cis4RevokeTxHash: randomHex(32) };
  }

  #nonce(account: string): bigint {
    return this.#nonces.get(account) ?? 1n;
  }

  // --- the audit log ------------------------------------------------------------------------

  async #record(
    entry: Omit<AuditEntry, "seq" | "prevHash" | "entryHash" | "createdAt">,
  ): Promise<AuditEntry> {
    const body = {
      ...entry,
      seq: this.#entries.length + 1,
      prevHash: this.#entries.at(-1)?.entryHash ?? "00".repeat(32),
      createdAt: this.#now(),
    };
    const recorded = { ...body, entryHash: toHex(await sha256(canonicalJson(body))) };
    this.#entries.push(recorded);
    return recorded;
  }

  #audit(query: URLSearchParams) {
    const mandateId = query.get("mandateId");
    const limit = Number(query.get("limit") ?? 50);
    const entries = this.#entries
      .filter((entry) => mandateId === null || entry.mandateId === Number(mandateId))
      .slice(-limit)
      .reverse();
    const latest = this.#anchors.at(-1);
    return {
      entries,
      latestAnchor:
        latest === undefined
          ? null
          : {
              epoch: latest.epoch,
              merkleRoot: latest.merkleRoot,
              registerDataTxHash: latest.registerDataTxHash,
              entryCount: latest.entryCount,
            },
    };
  }

  async #anchor() {
    const fromSeq = (this.#anchors.at(-1)?.toSeq ?? 0) + 1;
    const batch = this.#entries.slice(fromSeq - 1);
    if (batch.length === 0) {
      throw new Refusal(409, { error: "there is nothing new to anchor" });
    }
    const { root, proofs } = await merkleTree(batch.map((entry) => entry.entryHash));
    const anchor: Anchor = {
      epoch: this.#anchors.length + 1,
      merkleRoot: root,
      registerDataTxHash: randomHex(32),
      entryCount: batch.length,
      fromSeq,
      toSeq: fromSeq + batch.length - 1,
      proofs,
    };
    this.#anchors.push(anchor);
    const { proofs: _proofs, fromSeq: _from, toSeq: _to, ...shown } = anchor;
    this.#emit("audit_anchored", shown);
    return { ...shown, contractTxHash: randomHex(32) };
  }

  #proof(seq: number) {
    const entry = this.#entries[seq - 1];
    if (entry === undefined) {
      throw new Refusal(404, { error: "there is no such entry" });
    }
    const anchor = this.#anchors.find((a) => a.fromSeq <= seq && seq <= a.toSeq);
    if (anchor === undefined) {
      throw new Refusal(409, { error: "the entry is not anchored yet" });
    }
    return {
      entry,
      merkleRoot: anchor.merkleRoot,
      proof: anchor.proofs[seq - anchor.fromSeq] ?? [],
      registerDataTxHash: anchor.registerDataTxHash,
      // A mock has no chain to find the root on.
      verifiedOnChain: false,
    };
  }

  // --- presentations ------------------------------------------------------------------------

  async #tag(holder: string, challengeHex: string, statements: readonly RequiredStatement[]) {
    return toHex(
      await sha256(`${this.#zkSecret}|${holder}|${challengeHex}|${canonicalJson(statements)}`),
    );
  }

  #holder(key: string): Node | undefined {
    return [...this.#nodes.values()].find((node) => node.holderKey === key);
  }

  async #prove(body: {
    cis4HolderKey: string;
    merchantOrigin: string;
    payTo: string;
    amount: string;
    asset: string;
    challengeNonce: string;
    requiredStatements: readonly RequiredStatement[];
  }) {
    const holder = this.#holder(body.cis4HolderKey);
    if (holder === undefined || holder.credentialRevoked) {
      throw new Refusal(403, { error: "CREDENTIAL_REVOKED" });
    }
    const challengeHex = toHex(await zkChallenge(body));
    return {
      challengeHex,
      zkPresentation: {
        format: ZK_FORMAT,
        holder: body.cis4HolderKey,
        challengeHex,
        statements: body.requiredStatements,
        tag: await this.#tag(body.cis4HolderKey, challengeHex, body.requiredStatements),
      },
    };
  }

  /** Why a presentation does not answer `challengeHex` for `holderKey`, or `null` if it does. */
  async #presentationFault(
    presentation: ZkPresentation | null | undefined,
    holderKey: string,
    challengeHex: string,
    required: readonly RequiredStatement[],
  ): Promise<RejectCode | null> {
    if (presentation === null || presentation === undefined) {
      return "MISSING_ZK_PRESENTATION";
    }
    const holder = this.#holder(holderKey);
    if (holder === undefined || holder.credentialRevoked) {
      return "CREDENTIAL_REVOKED";
    }
    const statements = presentation["statements"] as readonly RequiredStatement[] | undefined;
    const genuine =
      presentation["format"] === ZK_FORMAT &&
      presentation["holder"] === holderKey &&
      Array.isArray(statements) &&
      presentation["tag"] ===
        (await this.#tag(holderKey, String(presentation["challengeHex"]), statements));
    const covers =
      genuine &&
      required.every((need) =>
        statements.some((has) => has.attribute === need.attribute && has.eq === need.eq),
      );
    // A presentation made for another order answers another challenge.
    return covers && presentation["challengeHex"] === challengeHex ? null : "INVALID_CHALLENGE";
  }

  async #verifyPresentation(body: {
    cis4HolderKey: string;
    challengeHex: string;
    requiredStatements: readonly RequiredStatement[];
    zkPresentation: ZkPresentation;
  }) {
    const fault = await this.#presentationFault(
      body.zkPresentation,
      body.cis4HolderKey,
      body.challengeHex,
      body.requiredStatements ?? [],
    );
    return {
      valid: fault === null,
      credentialStatus: fault === "CREDENTIAL_REVOKED" ? "Revoked" : "Active",
      ...(fault === null ? {} : { reason: fault }),
    };
  }

  // --- consent ------------------------------------------------------------------------------

  /** One payment a person is asked about: this mandate, this payee, this amount. */
  async #intent(mandateId: number, payTo: string, tokenId: string, value: bigint) {
    return toHex(await sha256(`cordon:intent:v1|${mandateId}|${payTo}|${tokenId}|${value}`));
  }

  async #park(
    node: Node,
    payTo: string,
    merchantTokenId: number | null,
    value: bigint,
    reason?: string,
  ): Promise<Consent> {
    const intentHash = await this.#intent(node.id, payTo, node.tokenId, value);
    const known = this.#consents.get(intentHash);
    if (known !== undefined && !known.used && Date.parse(known.expiresAt) > this.#now()) {
      return known;
    }
    const consent: Consent = {
      intentHash,
      mandateId: node.id,
      payTo,
      merchantTokenId,
      tokenId: node.tokenId,
      amount: String(value),
      approved: false,
      used: false,
      expiresAt: new Date(this.#now() + CONSENT_TTL).toISOString(),
      ...(reason === undefined ? {} : { reason }),
    };
    this.#consents.set(intentHash, consent);
    const { used: _used, ...shown } = consent;
    this.#emit("consent_requested", shown);
    return consent;
  }

  async #requestConsent(body: {
    mandateId: number;
    payTo: string;
    merchantTokenId?: number;
    amount: string;
    reason?: string;
  }) {
    const consent = await this.#park(
      this.#node(Number(body.mandateId)),
      body.payTo,
      body.merchantTokenId ?? null,
      amount(body.amount, "amount"),
      body.reason,
    );
    return { intentHash: consent.intentHash, txHash: randomHex(32), expiresAt: consent.expiresAt };
  }

  #approve(intentHash: string) {
    const consent = this.#consents.get(intentHash);
    if (consent === undefined || consent.used || Date.parse(consent.expiresAt) <= this.#now()) {
      throw new Refusal(404, { error: "ConsentNotFoundOrExpired" });
    }
    consent.approved = true;
    this.#emit("consent_approved", { intentHash, mandateId: consent.mandateId });
    return { ok: true, intentHash, approved: true };
  }

  // --- the Guardian's decision --------------------------------------------------------------

  /** The registry's verdict on a requirement's merchant, in the order of the badge checks. */
  async #merchantFault(requirement: PaymentRequirement): Promise<[RejectCode, string] | null> {
    const claimed = requirement.extra.cordonMandate;
    const entry = this.#registry.find(
      (e) => e.tokenId === claimed?.merchantTokenId && e.badge === claimed.merchantBadge,
    );
    if (entry === undefined) {
      return ["RecipientNotEligible", "the payee has no badge in the Agent Registry"];
    }
    if (!entry.active) {
      return ["BADGE_NOT_ACTIVE", `${entry.name}'s badge is revoked`];
    }
    const card = await this.#fetch(entry.cardUrl)
      .then(async (response) => (response.ok ? new Uint8Array(await response.arrayBuffer()) : null))
      .catch(() => null);
    if (card === null || toHex(await sha256(card)) !== entry.cardSha256) {
      return ["CARD_HASH_MISMATCH", `${entry.name}'s Agent Card is not the one it registered`];
    }
    if (entry.wallet !== requirement.payTo) {
      return ["PAYTO_WALLET_MISMATCH", `the payee is not ${entry.name}'s registered wallet`];
    }
    return null;
  }

  async #cosign(request: CosignRequest): Promise<Response> {
    const requirement = request.paymentRequirements;
    const mandateId = Number(request.mandateId);
    const node = this.#nodes.get(mandateId);
    let facts: PaymentFacts | null = null;
    try {
      facts = readPayment(request.partialSignedTx);
    } catch {
      // Not one token transfer: the Guardian reads no further.
    }
    const decisionId = facts === null ? randomHex(32) : toHex(facts.memo.decisionId);
    const merchantTokenId = requirement?.extra?.cordonMandate?.merchantTokenId ?? null;

    const decide = async (
      rejectCode: RejectCode | null,
      reason: string,
      extra: Record<string, unknown> = {},
    ): Promise<Response> => {
      const entry = await this.#record({
        decisionId,
        mandateId,
        lockAccount: node?.lockAccount ?? facts?.sender ?? "",
        merchantTokenId,
        payTo: facts?.payTo ?? requirement?.payTo ?? "",
        asset: facts?.tokenId ?? requirement?.asset ?? "",
        amount: facts?.amount ?? requirement?.amount ?? "0",
        decision: rejectCode === null ? "ALLOW" : "DENY",
        reason: rejectCode ?? "OK",
        txDigest: facts?.digestHex ?? "",
      });
      this.#emit(rejectCode === null ? "cosign_allow" : "cosign_deny", entry);
      return rejectCode === null
        ? json(200, { approved: true, decisionId, auditSeq: entry.seq, ...extra })
        : json(403, {
            approved: false,
            decisionId,
            rejectCode,
            reason,
            auditSeq: entry.seq,
            ...extra,
          });
    };

    if (facts === null) {
      return decide(
        "FORBIDDEN_TX_TYPE",
        "the Guardian co-signs one token transfer and nothing else",
      );
    }
    if (node === undefined) {
      return decide("MandateNotFound", "there is no such mandate");
    }
    const agentSignature = request.partialSignedTx.signatures.sender["0"]?.[KEY_INDEX.agent];
    if (!(await verifies(agentSignature, facts.digestHex, node.holderKey))) {
      return decide("INVALID_SIGNATURE", "the mandate's agent did not sign this payment");
    }
    if (
      facts.sender !== node.lockAccount ||
      facts.sponsor !== requirement.extra.feePayer ||
      facts.payTo !== requirement.payTo ||
      facts.amount !== requirement.amount ||
      facts.tokenId !== requirement.asset ||
      facts.memo.mandateId !== mandateId ||
      toHex(facts.memo.reqHash) !== toHex(await requirementHash(requirement))
    ) {
      return decide("REQUIREMENTS_MISMATCH", "the payment is not the one the merchant asked for");
    }
    if (this.#decisions.has(decisionId)) {
      return decide("DuplicateDecisionId", "this decision was made before");
    }

    // Who is paid comes first: the badge checks, before the mandate is asked anything.
    if (node.requireVerified) {
      const fault = await this.#merchantFault(requirement);
      if (fault !== null) {
        return decide(...fault);
      }
    }

    // The contract's `check_draw`, in its order (TECH_SPEC.md, 3.2).
    const value = BigInt(facts.amount);
    const now = this.#now();
    if (this.#revoked(node)) {
      return decide("MandateOrAncestorRevoked", "the mandate or one above it is revoked");
    }
    if (facts.tokenId !== node.tokenId) {
      return decide("LockTokenNotPermitted", `the mandate pays in ${node.tokenId} alone`);
    }
    if (now > node.expiry) {
      return decide("LockExpired", "the mandate has expired");
    }
    if ((Number(request.scopeBit) & node.scopeMask) === 0) {
      return decide("RecipientCategoryDenied", "the mandate does not cover this kind of purchase");
    }
    if (node.recipients !== "Any" && !node.recipients.Limited.includes(facts.payTo)) {
      return decide("RecipientNotEligible", "the payee is not on the mandate's list");
    }
    if (value > node.maxPerTx) {
      return decide("PerTxLimitExceeded", "the amount is above the limit per payment");
    }
    const spentToday = now - node.dailyStart >= DAY ? 0n : node.dailySpent;
    if (spentToday + value > node.dailyLimit) {
      return decide("DailyLimitExceeded", "the amount is above what is left of today's limit");
    }
    if (value > node.totalCap - node.spent - node.reserved) {
      return decide("TotalCapExceeded", "the amount is above what is left of the mandate");
    }
    let consent: Consent | null = null;
    if (value > node.consentThreshold) {
      consent = await this.#park(node, facts.payTo, merchantTokenId, value);
      if (!consent.approved) {
        return decide("HumanConsentRequired", "a person has to approve a payment this large", {
          pendingConsent: { intentHash: consent.intentHash },
        });
      }
    }

    const asked = requirement.extra.cordonMandate;
    if (asked?.requiredStatements !== undefined && asked.requiredStatements.length > 0) {
      const entry = this.#registry.find((e) => e.tokenId === asked.merchantTokenId);
      const challenge = await zkChallenge({
        // The merchant's origin is its registered card's: a presentation is bound to it.
        merchantOrigin: entry === undefined ? "" : new URL(entry.cardUrl).origin,
        payTo: requirement.payTo,
        amount: requirement.amount,
        asset: requirement.asset,
        challengeNonce: asked.challengeNonce,
      });
      const fault = await this.#presentationFault(
        request.zkPresentation,
        node.holderKey,
        toHex(challenge),
        asked.requiredStatements,
      );
      if (fault !== null) {
        return decide(fault, "the presentation does not prove what the merchant asks for");
      }
    }

    if (consent !== null) {
      consent.used = true;
    }
    // ponytail: approved payments that never settle are not held against the limits; the
    // live Guardian keeps reservations for that.
    this.#decisions.set(decisionId, {
      mandateId,
      amount: value,
      digestHex: facts.digestHex,
      expiry: facts.expiry,
      settled: false,
    });
    const both = toWire(
      await signWithKey(fromWire(request.partialSignedTx), KEY_INDEX.guardian, this.#guardianKey),
    ).signatures.sender;
    return decide(null, "OK", {
      guardianSigHex: both["0"]?.[KEY_INDEX.guardian],
      fullSenderSignatures: both,
    });
  }

  /** The leaked-key demo: what the agent's key can do alone. Here, a rule; live, the node. */
  async #attack(body: {
    mandateId: number;
    attackerAddress: string;
    amount: string;
    attackType: "single_sig_transfer" | "update_credential_keys";
  }) {
    const node = this.#node(Number(body.mandateId));
    const direct = body.attackType === "single_sig_transfer";
    const errorCode = direct ? "THRESHOLD_NOT_MET" : "FORBIDDEN_TX_TYPE";
    const entry = await this.#record({
      decisionId: randomHex(32),
      mandateId: node.id,
      lockAccount: node.lockAccount,
      merchantTokenId: null,
      payTo: String(body.attackerAddress ?? ""),
      asset: node.tokenId,
      amount: String(body.amount ?? "0"),
      decision: "DENY",
      reason: errorCode,
      txDigest: "",
    });
    const result = {
      blocked: true,
      layer: direct ? "L1_NODE" : "GUARDIAN_POLICY",
      errorCode,
      rawNodeError: direct
        ? `mock: 1 of the ${LOCK_THRESHOLD} signatures the account needs; a node refuses this before it runs`
        : "",
      auditSeq: entry.seq,
      lockAccountBalanceAfter: String(this.#balances.get(node.lockAccount) ?? 0n),
    };
    this.#emit("attack_blocked", { mandateId: node.id, attackType: body.attackType, ...result });
    return result;
  }

  // --- the facilitator ----------------------------------------------------------------------

  async #health() {
    this.#guardianPublicKey ||= toHex(await ed.getPublicKeyAsync(this.#guardianKey));
    return {
      ok: true,
      mock: true,
      network: CORDON_NETWORK,
      contracts: { cordonMandate: "mock", cis4: "mock", cis8004: "12802,0", cis8: "12801,0" },
      sponsorAddress: await this.sponsor(),
      sponsorCcdBalance: "0",
      guardianPubKey: this.#guardianPublicKey,
    };
  }

  async #supported() {
    return {
      kinds: [
        {
          x402Version: X402_VERSION,
          scheme: "exact",
          network: CORDON_NETWORK,
          extra: { feePayer: await this.sponsor(), extensions: ["cordonMandate"] },
        },
      ],
    };
  }

  /** Why a payment may not settle, or what settles. */
  async #checked(body: {
    paymentPayload: PaymentPayload;
    paymentRequirements: PaymentRequirement;
  }) {
    const { paymentPayload: payload, paymentRequirements: requirement } = body;
    if (canonicalJson(payload?.accepted) !== canonicalJson(requirement)) {
      return { fault: "REQUIREMENTS_MISMATCH" } as const;
    }
    let facts: PaymentFacts;
    try {
      facts = readPayment(payload.payload.signedTransaction);
    } catch {
      return { fault: "FORBIDDEN_TX_TYPE" } as const;
    }
    const decisionId = toHex(facts.memo.decisionId);
    const decision = this.#decisions.get(decisionId);
    const node = this.#nodes.get(facts.memo.mandateId);
    const signatures = payload.payload.signedTransaction.signatures.sender["0"] ?? {};
    await this.#health();
    if (
      decision === undefined ||
      node === undefined ||
      decision.digestHex !== facts.digestHex ||
      facts.payTo !== requirement.payTo ||
      facts.amount !== requirement.amount ||
      facts.tokenId !== requirement.asset ||
      facts.sponsor !== (await this.sponsor()) ||
      !(await verifies(signatures[KEY_INDEX.agent], facts.digestHex, node.holderKey)) ||
      !(await verifies(signatures[KEY_INDEX.guardian], facts.digestHex, this.#guardianPublicKey))
    ) {
      return { fault: "INVALID_SIGNATURE", payer: facts.sender } as const;
    }
    if (decision.settled) {
      return { fault: "DuplicateDecisionId", payer: facts.sender } as const;
    }
    if (facts.expiry * 1000 < this.#now()) {
      return { fault: "LockExpired", payer: facts.sender } as const;
    }
    // A mandate revoked between the co-signature and the settlement pays nothing.
    if (this.#revoked(node)) {
      return { fault: "MandateOrAncestorRevoked", payer: facts.sender } as const;
    }
    if ((this.#balances.get(node.lockAccount) ?? 0n) < decision.amount) {
      return { fault: "insufficient token balance", payer: facts.sender } as const;
    }
    return { facts, decision, decisionId, node } as const;
  }

  async #verify(body: { paymentPayload: PaymentPayload; paymentRequirements: PaymentRequirement }) {
    const checked = await this.#checked(body);
    return "fault" in checked
      ? {
          isValid: false,
          invalidReason: checked.fault,
          ...("payer" in checked ? { payer: checked.payer } : {}),
        }
      : { isValid: true, payer: checked.facts.sender };
  }

  async #settle(body: { paymentPayload: PaymentPayload; paymentRequirements: PaymentRequirement }) {
    const checked = await this.#checked(body);
    if ("fault" in checked) {
      return { success: false, network: CORDON_NETWORK, errorReason: checked.fault };
    }
    const { node, decision, decisionId, facts } = checked;
    const now = this.#now();
    if (now - node.dailyStart >= DAY) {
      node.dailyStart = now;
      node.dailySpent = 0n;
    }
    decision.settled = true;
    node.spent += decision.amount;
    node.dailySpent += decision.amount;
    this.#balances.set(
      node.lockAccount,
      (this.#balances.get(node.lockAccount) ?? 0n) - decision.amount,
    );
    this.#nonces.set(node.lockAccount, this.#nonce(node.lockAccount) + 1n);
    const transaction = randomHex(32);
    this.#emit("payment_settled", {
      mandateId: node.id,
      decisionId,
      payTo: facts.payTo,
      amount: facts.amount,
      asset: facts.tokenId,
      transaction,
    });
    this.#emit("mandate_updated", { mandateId: node.id });
    return { success: true, transaction, network: CORDON_NETWORK, payer: facts.sender };
  }

  // --- the rest -----------------------------------------------------------------------------

  #startSession(body: { statements?: string[] }) {
    const sessionId = randomHex(8);
    this.#sessions.set(sessionId, {
      created: this.#now(),
      asked: body.statements ?? [],
      vaaTxHash: randomHex(32),
    });
    return {
      sessionId,
      qrPayload: `cordon-mock://verify-and-access/${sessionId}`,
      deeplink: `cordon-mock://verify-and-access/${sessionId}`,
      vraTxHash: randomHex(32),
    };
  }

  /** A mock session verifies itself after three seconds: there is no ID App to scan with. */
  #session(sessionId: string) {
    const session = this.#sessions.get(sessionId);
    if (session === undefined) {
      throw new Refusal(404, { error: "there is no such session" });
    }
    if (this.#now() - session.created < 3000) {
      return { status: "pending" };
    }
    return {
      status: "verified",
      vaaTxHash: session.vaaTxHash,
      verifiedAttributes: Object.fromEntries(session.asked.map((statement) => [statement, true])),
    };
  }

  #export(id: number) {
    const node = this.#node(id);
    const lockConfigV0: LockConfigV0 = {
      version: 0,
      variant: "simpleV0",
      holders: [node.rootPrincipal],
      roles: [
        { account: node.agentAccount, roles: ["Send"] },
        { account: node.rootPrincipal, roles: ["Release", "Cancel"] },
      ],
      tokens: [node.tokenId],
      recipients: node.recipients,
      expiry: new Date(node.expiry).toISOString(),
      metadata: { mandateId: id, consentAnchorTx: "", enhancedPredicateContract: "<mock,0>" },
    };
    return {
      lockConfigV0,
      // The live exporter writes the P11 encoding; this is the same value as plain CBOR.
      cborHex: Cbor.toHexString(Cbor.encode(lockConfigV0)),
      p11DevnetEligible: false,
    };
  }
}
