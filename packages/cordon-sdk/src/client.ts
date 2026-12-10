/**
 * Typed clients for `cordon-guardian` (:4001) and `cordon-facilitator` (:4002), as
 * TECH_SPEC.md sections 4.1 and 4.2 describe them. They use `fetch` alone, so they run in a
 * browser and in Node alike.
 */
import type {
  AttackResult,
  AuditAnchor,
  AuditEntry,
  AuditProof,
  CosignRequest,
  CosignResponse,
  CreateMandateParams,
  GuardianEvent,
  GuardianEventName,
  GuardianHealth,
  LockConfigV0,
  MandateView,
  PaymentPayload,
  PaymentRequirement,
  PendingConsentView,
  RequiredStatement,
  SettleResponse,
  SubDelegateParams,
  VerifyResponse,
  ZkPresentation,
  ZkProveRequest,
} from "./types.ts";

export interface ServiceOptions {
  readonly baseUrl: string;
  /** Defaults to the global `fetch`. */
  readonly fetch?: typeof fetch;
}

/** A service answered with a status the call does not expect. */
export class CordonApiError extends Error {
  override readonly name = "CordonApiError";
  constructor(
    readonly status: number,
    readonly body: unknown,
    path: string,
  ) {
    const said = (body as { error?: unknown } | null)?.error;
    super(`${path} answered ${status}${typeof said === "string" ? `: ${said}` : ""}`);
  }
}

class Service {
  constructor(protected readonly options: ServiceOptions) {}

  protected fetch(path: string, init?: RequestInit): Promise<Response> {
    return (this.options.fetch ?? fetch)(new URL(path, this.options.baseUrl), init);
  }

  /** `accept` lists the statuses other than 2xx whose body is an answer, not a failure. */
  protected async call<T>(
    method: "GET" | "POST",
    path: string,
    body?: unknown,
    accept: readonly number[] = [],
  ): Promise<T> {
    const response = await this.fetch(path, {
      method,
      ...(body === undefined
        ? {}
        : { headers: { "content-type": "application/json" }, body: JSON.stringify(body) }),
    });
    const parsed: unknown = await response.json().catch(() => null);
    if (!response.ok && !accept.includes(response.status)) {
      throw new CordonApiError(response.status, parsed, path);
    }
    return parsed as T;
  }
}

export interface VaSession {
  readonly sessionId: string;
  readonly qrPayload: string;
  readonly deeplink: string;
  readonly vraTxHash: string;
  /** The anchored `ConcordiumVerificationRequestV1`, to send to the ID app. */
  readonly request: unknown;
}

export interface VaSessionStatus {
  readonly status: "pending" | "verified" | "failed";
  readonly vaaTxHash?: string;
  readonly verifiedAttributes?: Readonly<Record<string, boolean>>;
  readonly failureReason?: string | null;
}

export interface MandateDetails {
  readonly mandate: MandateView;
  readonly pendingConsents: readonly PendingConsentView[];
  /** The agent's key, published on purpose: it cannot move the money alone. Testnet only. */
  readonly leakedKeyDemo?: {
    readonly pubKeyHex: string;
    readonly privKeyHex: string;
    readonly lockAccount: string;
  };
  /** The nonce the Guardian accepts next from the lock account; not given by the mock. */
  readonly nextNonce?: number | null;
}

/** A visitor's demo session: a sub-mandate, and the token that speaks for it as its principal. */
export interface DemoSession {
  readonly mandateId: number;
  readonly token: string;
  /** ISO 8601: the mandate stops paying then, and what it did not spend returns. */
  readonly expiresAt: string;
}

export class GuardianClient extends Service {
  health(): Promise<GuardianHealth> {
    return this.call("GET", "/health");
  }

  /** `connectionId`: the WalletConnect topic the ID app is reached over, which the request is bound to. */
  createVaSession(
    principalAccount: string,
    statements: readonly ("age18" | "eu" | "notSanctioned")[],
    connectionId?: string,
  ): Promise<VaSession> {
    return this.call("POST", "/api/va/session", {
      principalAccount,
      statements,
      ...(connectionId === undefined ? {} : { connectionId }),
    });
  }

  vaSession(sessionId: string): Promise<VaSessionStatus> {
    return this.call("GET", `/api/va/session/${encodeURIComponent(sessionId)}`);
  }

  /** The ID app's answer, as it gave it: the Guardian verifies it on chain and anchors the audit. */
  vaPresentation(sessionId: string, presentation: unknown): Promise<VaSessionStatus> {
    return this.call("POST", `/api/va/session/${encodeURIComponent(sessionId)}/presentation`, {
      presentation,
    });
  }

  registerLocal(body: {
    readonly createTxHash: string;
    readonly mandateId: number;
    readonly lockAccount: string;
    readonly agentPubKey: string;
    readonly agentPrivKeyDemo?: string;
  }): Promise<{
    readonly mandate: MandateView;
    readonly cis4CredentialTxHash: string;
    readonly consentAnchorTxHash: string;
  }> {
    return this.call("POST", "/api/mandates/register-local", body);
  }

  async mandates(principal?: string): Promise<readonly MandateView[]> {
    const query = principal === undefined ? "" : `?principal=${encodeURIComponent(principal)}`;
    const { mandates } = await this.call<{ mandates: MandateView[] }>(
      "GET",
      `/api/mandates${query}`,
    );
    return mandates;
  }

  mandate(id: number): Promise<MandateDetails> {
    return this.call("GET", `/api/mandates/${id}`);
  }

  /** The Guardian's decision: a refusal (403) is an answer too. */
  cosign(request: CosignRequest): Promise<CosignResponse> {
    return this.call("POST", "/api/cosign", request, [403]);
  }

  zkProve(
    request: ZkProveRequest,
  ): Promise<{ readonly challengeHex: string; readonly zkPresentation: ZkPresentation }> {
    return this.call("POST", "/api/zk/prove", request);
  }

  zkVerify(request: {
    readonly cis4HolderKey: string;
    readonly challengeHex: string;
    readonly requiredStatements: readonly RequiredStatement[];
    readonly zkPresentation: ZkPresentation;
  }): Promise<{
    readonly valid: boolean;
    readonly credentialStatus: "Active" | "Revoked" | "Expired";
    readonly reason?: string;
  }> {
    return this.call("POST", "/api/zk/verify", request);
  }

  requestConsent(body: {
    readonly mandateId: number;
    readonly payTo: string;
    readonly merchantTokenId?: number;
    readonly tokenId: string;
    readonly amount: string;
    readonly reqHash: string;
    readonly reason?: string;
  }): Promise<{
    readonly intentHash: string;
    readonly txHash: string;
    readonly expiresAt: string;
  }> {
    return this.call("POST", "/api/consents/request", body);
  }

  approveConsent(
    intentHash: string,
    approveTxHash: string,
  ): Promise<{ readonly ok: true; readonly intentHash: string; readonly approved: true }> {
    return this.call("POST", `/api/consents/${intentHash}/approve`, { approveTxHash });
  }

  revoke(
    mandateId: number,
    body: { readonly revokeTxHash: string; readonly cis4RevokeTxHash?: string },
  ): Promise<{
    readonly ok: true;
    readonly mandateId: number;
    readonly revokedAt: string;
    readonly cis4RevokeTxHash: string;
  }> {
    return this.call("POST", `/api/mandates/${mandateId}/revoke`, body);
  }

  attackLeakedKey(body: {
    readonly mandateId: number;
    readonly attackerAddress: string;
    readonly amount: string;
    readonly attackType: "single_sig_transfer" | "update_credential_keys";
  }): Promise<AttackResult> {
    return this.call("POST", "/api/attack/leaked-key", body);
  }

  audit(filter: { readonly mandateId?: number; readonly limit?: number } = {}): Promise<{
    readonly entries: readonly AuditEntry[];
    readonly latestAnchor: AuditAnchor | null;
  }> {
    const query = new URLSearchParams();
    if (filter.mandateId !== undefined) {
      query.set("mandateId", String(filter.mandateId));
    }
    query.set("limit", String(filter.limit ?? 50));
    return this.call("GET", `/api/audit?${query}`);
  }

  auditProof(seq: number): Promise<AuditProof> {
    return this.call("GET", `/api/audit/${seq}/proof`);
  }

  anchorAudit(): Promise<AuditAnchor & { readonly contractTxHash: string }> {
    return this.call("POST", "/api/audit/anchor", {});
  }

  pllExport(mandateId: number): Promise<{
    readonly lockConfigV0: LockConfigV0;
    readonly cborHex: string;
    readonly p11DevnetEligible: boolean;
  }> {
    return this.call("GET", `/api/mandates/${mandateId}/pll-export`);
  }

  /**
   * Follows the Guardian's events until the stream ends or `signal` aborts; an abort
   * rejects, as `fetch` does.
   */
  async events(onEvent: (event: GuardianEvent) => void, signal?: AbortSignal): Promise<void> {
    const response = await this.fetch("/api/events", {
      headers: { accept: "text/event-stream" },
      ...(signal === undefined ? {} : { signal }),
    });
    if (!response.ok || response.body === null) {
      throw new CordonApiError(response.status, null, "/api/events");
    }
    const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
    let buffer = "";
    for (;;) {
      const { done, value } = await reader.read();
      if (done) {
        return;
      }
      const blocks = (buffer + value).split("\n\n");
      buffer = blocks.pop() ?? "";
      for (const block of blocks) {
        const lines = block.split("\n");
        const name = lines
          .find((line) => line.startsWith("event:"))
          ?.slice(6)
          .trim();
        const data = lines
          .filter((line) => line.startsWith("data:"))
          .map((line) => line.slice(5).trimStart())
          .join("\n");
        if (name === undefined || data === "") {
          continue;
        }
        try {
          onEvent({ event: name as GuardianEventName, data: JSON.parse(data) });
        } catch {
          // An event that is not JSON is skipped: the next request shows the state anyway.
        }
      }
    }
  }

  // --- demo sessions: the Guardian signs as the principal, for whoever holds the token -----

  /** A sub-mandate of the demo's mandate for this visitor. Too many open is a 429. */
  demoSessionStart(): Promise<DemoSession> {
    return this.call("POST", "/api/demo/session", {});
  }

  demoSessionApprove(session: DemoSession, intentHash: string): Promise<{ readonly ok: true }> {
    return this.call("POST", `/api/demo/session/${session.mandateId}/approve`, {
      token: session.token,
      intentHash,
    });
  }

  /** The session's kill switch: its mandate stops and its unspent budget returns. */
  demoSessionRevoke(session: DemoSession): Promise<{ readonly ok: true }> {
    return this.call("POST", `/api/demo/session/${session.mandateId}/revoke`, {
      token: session.token,
    });
  }

  // --- the mock backend only: what a wallet and the contract do on the live one ------------

  /** Mock only: creates a root mandate, its lock account and its agent key. */
  mockCreateMandate(params: CreateMandateParams): Promise<MandateDetails> {
    return this.call("POST", "/mock/mandates", params);
  }

  /** Mock only: the contract's `sub_delegate`. A refusal (409) is an answer. */
  mockSubDelegate(
    params: SubDelegateParams,
  ): Promise<
    | (MandateDetails & { readonly ok: true })
    | { readonly ok: false; readonly rejectCode: string; readonly reason: string }
  > {
    return this.call("POST", "/mock/sub-delegate", params, [409]);
  }

  /** Mock only: the account's next nonce, which the node gives on the live network. */
  async mockNonce(account: string): Promise<bigint> {
    const { nonce } = await this.call<{ nonce: number }>("GET", `/mock/nonce/${account}`);
    return BigInt(nonce);
  }
}

export class FacilitatorClient extends Service {
  health(): Promise<{
    readonly ok: boolean;
    readonly sponsorAddress: string;
    readonly sponsorCcdBalance: string;
  }> {
    return this.call("GET", "/health");
  }

  supported(): Promise<{
    readonly kinds: readonly {
      readonly x402Version: number;
      readonly scheme: string;
      readonly network: string;
      readonly extra: { readonly feePayer: string; readonly extensions?: readonly string[] };
    }[];
  }> {
    return this.call("GET", "/supported");
  }

  verify(
    paymentPayload: PaymentPayload,
    paymentRequirements: PaymentRequirement,
  ): Promise<VerifyResponse> {
    return this.call("POST", "/verify", { paymentPayload, paymentRequirements });
  }

  settle(
    paymentPayload: PaymentPayload,
    paymentRequirements: PaymentRequirement,
  ): Promise<SettleResponse> {
    return this.call("POST", "/settle", { paymentPayload, paymentRequirements });
  }
}
