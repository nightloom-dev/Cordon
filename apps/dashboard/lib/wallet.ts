/**
 * The principal's wallet on the live network: the Concordium Browser Wallet signs each of
 * the principal's calls to the mandate contract, and the Guardian is told the transaction
 * once it is sent (it waits for finality itself).
 */
"use client";

import {
  detectConcordiumProvider,
  type SmartContractParameters,
  type WalletApi,
} from "@concordium/browser-wallet-api-helpers";
import {
  AccountTransactionType,
  CcdAmount,
  ContractAddress,
  Energy,
  ReceiveName,
} from "@concordium/web-sdk";
import {
  approveConsentParameter,
  type CreateMandateParams,
  createMandateParameter,
  type GuardianClient,
  type GuardianHealth,
  MANDATE_CONTRACT_NAME,
  MANDATE_PARAMETER_SCHEMAS,
  type MandateEntrypoint,
  type MandateSetup,
  type MandateView,
  parseContractAddress,
  revokeBranchParameter,
  type SubDelegateParams,
  subDelegateParameter,
} from "@cordon/sdk/browser";

/**
 * What the testnet bootstrap set up, public values only (`scripts/dashboard-env.ts` writes
 * them into `apps/dashboard/.env.local`).
 */
const SETUP = {
  lockAccount: process.env["NEXT_PUBLIC_LOCK_ACCOUNT"] ?? "",
  agentAccount: process.env["NEXT_PUBLIC_AGENT_ACCOUNT"] ?? "",
  agentTokenId: process.env["NEXT_PUBLIC_AGENT_TOKEN_ID"] ?? "",
  agentHolderKey: process.env["NEXT_PUBLIC_AGENT_K2_PUBKEY"] ?? "",
  subagentAccount: process.env["NEXT_PUBLIC_SUBAGENT_ACCOUNT"] ?? "",
  subagentTokenId: process.env["NEXT_PUBLIC_SUBAGENT_TOKEN_ID"] ?? "",
  subagentHolderKey: process.env["NEXT_PUBLIC_SUBAGENT_HOLDER_KEY"] ?? "",
  tokenId: process.env["NEXT_PUBLIC_PLT_TOKEN_ID"] ?? "EUDemo",
};

// Energy for one call, as the Guardian gives it (MANDATE_UPDATE_ENERGY in chain_ops.rs).
const ENERGY = 60_000n;
// How long a sent transaction may take to show in the Guardian's index.
const INDEX_WAIT_MS = 60_000;

let provider: Promise<WalletApi> | null = null;

function wallet(): Promise<WalletApi> {
  provider ??= detectConcordiumProvider(3000).catch((error: unknown) => {
    provider = null;
    throw new Error("Install the Concordium Browser Wallet to sign as the principal.", {
      cause: error,
    });
  });
  return provider;
}

/** The principal's account: the wallet's selected one, asked for if none is connected yet. */
export async function principalAccount(): Promise<string> {
  const api = await wallet();
  const account = (await api.getMostRecentlySelectedAccount()) ?? (await api.requestAccounts())[0];
  if (account === undefined) {
    throw new Error("Connect an account in the Concordium Browser Wallet.");
  }
  return account;
}

async function send(
  health: GuardianHealth,
  account: string,
  entrypoint: MandateEntrypoint,
  parameter: object,
): Promise<string> {
  const { index, subindex } = parseContractAddress(health.contracts.cordonMandate);
  return (await wallet()).sendTransaction(
    account,
    AccountTransactionType.Update,
    {
      amount: CcdAmount.zero(),
      address: ContractAddress.create(index, subindex),
      receiveName: ReceiveName.fromString(`${MANDATE_CONTRACT_NAME}.${entrypoint}`),
      maxContractExecutionEnergy: Energy.create(ENERGY),
    },
    // The SDK's builders write what the schema reads (packages/cordon-sdk/test/mandate.test.ts).
    parameter as SmartContractParameters,
    { type: "parameter", value: MANDATE_PARAMETER_SCHEMAS[entrypoint] },
  );
}

function need(name: string, value: string): string {
  if (value === "") {
    throw new Error(
      `${name} is not set: run scripts/dashboard-env.ts after the testnet bootstrap.`,
    );
  }
  return value;
}

const flat = (mandate: MandateView): MandateView[] => [mandate, ...mandate.children.flatMap(flat)];

/** The first mandate of the principal's that `isNew` picks, once the Guardian indexes it. */
async function newMandate(
  guardian: GuardianClient,
  account: string,
  isNew: (mandate: MandateView) => boolean,
): Promise<MandateView> {
  const until = Date.now() + INDEX_WAIT_MS;
  while (Date.now() < until) {
    const found = (await guardian.mandates(account)).flatMap(flat).find(isNew);
    if (found !== undefined) {
      return found;
    }
    await new Promise((resolve) => setTimeout(resolve, 2000));
  }
  throw new Error(
    "The transaction was sent, but the mandate has not shown up yet. Refresh in a minute.",
  );
}

async function known(guardian: GuardianClient, account: string): Promise<MandateView[]> {
  return (await guardian.mandates(account)).flatMap(flat);
}

/** The principal's four calls, signed by the wallet. */
export function walletPrincipal(guardian: GuardianClient, health: GuardianHealth) {
  return {
    async createMandate(terms: CreateMandateParams): Promise<number> {
      const account = await principalAccount();
      const setup: MandateSetup = {
        principalAccount: account,
        lockAccount: need("NEXT_PUBLIC_LOCK_ACCOUNT", SETUP.lockAccount),
        agentAccount: need("NEXT_PUBLIC_AGENT_ACCOUNT", SETUP.agentAccount),
        agentTokenId: Number(need("NEXT_PUBLIC_AGENT_TOKEN_ID", SETUP.agentTokenId)),
        agentHolderKey: need("NEXT_PUBLIC_AGENT_K2_PUBKEY", SETUP.agentHolderKey),
        tokenId: SETUP.tokenId,
        vaaTxHash: terms.vaaTxHash ?? null,
      };
      const before = await known(guardian, account);
      // The agent's key holds one CIS-4 credential: a lock account serves one root mandate.
      const taken = before.find((m) => m.parentId === null && m.lockAccount === setup.lockAccount);
      if (taken !== undefined) {
        throw new Error(
          `The lock account already serves mandate #${taken.id}. Set up a new lock account for another.`,
        );
      }
      const txHash = await send(
        health,
        account,
        "create_mandate",
        await createMandateParameter(terms, setup),
      );
      const created = await newMandate(
        guardian,
        account,
        (m) => m.parentId === null && m.lockAccount === setup.lockAccount,
      );
      // The Guardian anchors the consent and issues the agent's delegation credential.
      await guardian.registerLocal({
        createTxHash: txHash,
        mandateId: created.id,
        lockAccount: setup.lockAccount,
        agentPubKey: setup.agentHolderKey,
      });
      return created.id;
    },

    // Resolves to why it was refused, or `null` when it went through.
    async subDelegate(p: SubDelegateParams): Promise<string | null> {
      const account = await principalAccount();
      const child = {
        ...p,
        childAgentAccount: need("NEXT_PUBLIC_SUBAGENT_ACCOUNT", SETUP.subagentAccount),
        childAgentTokenId: Number(need("NEXT_PUBLIC_SUBAGENT_TOKEN_ID", SETUP.subagentTokenId)),
        childCis4HolderKey: need("NEXT_PUBLIC_SUBAGENT_HOLDER_KEY", SETUP.subagentHolderKey),
      };
      const before = new Set((await known(guardian, account)).map((m) => m.id));
      let txHash: string;
      try {
        txHash = await send(health, account, "sub_delegate", subDelegateParameter(child));
      } catch (error) {
        return error instanceof Error ? error.message : String(error);
      }
      const created = await newMandate(
        guardian,
        account,
        (m) => m.parentId === p.parentId && !before.has(m.id),
      );
      await guardian.registerLocal({
        createTxHash: txHash,
        mandateId: created.id,
        lockAccount: created.lockAccount,
        agentPubKey: child.childCis4HolderKey,
      });
      return null;
    },

    async approveConsent(intentHash: string): Promise<void> {
      const account = await principalAccount();
      const txHash = await send(
        health,
        account,
        "approve_consent",
        approveConsentParameter(intentHash),
      );
      await guardian.approveConsent(intentHash, txHash);
    },

    async revoke(mandateId: number): Promise<void> {
      const account = await principalAccount();
      const txHash = await send(health, account, "revoke_branch", revokeBranchParameter(mandateId));
      await guardian.revoke(mandateId, { revokeTxHash: txHash });
    },
  };
}
