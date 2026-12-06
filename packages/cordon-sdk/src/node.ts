/** What needs Node: the Concordium node's gRPC API. Kept out of the browser's bundle. */
import {
  AccountAddress,
  buildAccountSigner,
  CcdAmount,
  ContractAddress,
  ContractEvent,
  deserializeTypeValue,
  Energy,
  ReceiveName,
  type SimpleWalletFormat,
  serializeTypeValue,
  TransactionExpiry,
  TransactionHash,
  TransactionKindString,
} from "@concordium/web-sdk";
import { ConcordiumGRPCNodeClient, credentials } from "@concordium/web-sdk/nodejs";
import { Transaction } from "@concordium/web-sdk/transactions";
import type { GuardianClient } from "./client.ts";
import {
  MANDATE_CONTRACT_NAME,
  MANDATE_ERROR_SCHEMA,
  MANDATE_EVENT_SCHEMA,
  MANDATE_PARAMETER_SCHEMAS,
  type MandateEntrypoint,
  parseContractAddress,
} from "./mandate.ts";

/** Energy for one call to the mandate contract, as the Guardian gives it (chain_ops.rs). */
const MANDATE_ENERGY = 60_000n;

export const TESTNET_GRPC = "https://grpc.testnet.concordium.com:20000";

/** Reads an account's next nonce from the node at `endpoint`. */
export function nodeNonce(endpoint: string = TESTNET_GRPC): (account: string) => Promise<bigint> {
  const url = new URL(endpoint);
  const client = new ConcordiumGRPCNodeClient(
    url.hostname,
    Number(url.port || 20000),
    url.protocol === "https:" ? credentials.createSsl() : credentials.createInsecure(),
  );
  return async (account) =>
    (await client.getNextAccountNonce(AccountAddress.fromBase58(account))).nonce.value;
}

/** The nonce source for a backend: the mock's own ledger, or the node. */
export async function nonceFor(
  guardian: GuardianClient,
  endpoint?: string,
): Promise<(account: string) => Promise<bigint>> {
  return (await guardian.health()).mock === true
    ? (account) => guardian.mockNonce(account)
    : nodeNonce(endpoint);
}

const schemaBytes = (base64: string) => new Uint8Array(Buffer.from(base64, "base64")).buffer;

/** A contract error code as the name of the contract's `CordonError` variant. */
export function mandateErrorName(code: number): string {
  try {
    const value = deserializeTypeValue(
      Uint8Array.of(-code - 1).buffer,
      schemaBytes(MANDATE_ERROR_SCHEMA),
    );
    return Object.keys(value as object)[0] ?? `error ${code}`;
  } catch {
    return `error ${code}`;
  }
}

/** An event the mandate contract logged, as `{ Variant: fields }`. */
export function readMandateEvent(event: Uint8Array): Record<string, Record<string, unknown>> {
  const value = deserializeTypeValue(
    new Uint8Array(event).buffer,
    schemaBytes(MANDATE_EVENT_SCHEMA),
  ) as Record<string, [Record<string, unknown>]>;
  // Each variant holds one struct: `{ Variant: [fields] }` as the schema reads it.
  return Object.fromEntries(Object.entries(value).map(([name, [fields]]) => [name, fields]));
}

/** An account key export, the Browser Wallet's or the genesis format. */
export function readKeyExport(json: string): SimpleWalletFormat & { verifyKey: string } {
  const parsed = JSON.parse(json);
  const account = (parsed.value ?? parsed) as SimpleWalletFormat;
  const verifyKey = account.accountKeys?.keys?.[0]?.keys?.[0]?.verifyKey;
  if (typeof account.address !== "string" || typeof verifyKey !== "string") {
    throw new Error("not an account key export");
  }
  return { ...account, verifyKey };
}

/** A call to the mandate contract once final: refused (`rejectCode`) or with the events it logged. */
export interface MandateCall {
  readonly txHash: string;
  readonly rejectCode: string | null;
  readonly events: readonly Record<string, Record<string, unknown>>[];
}

/**
 * Sends a call to the mandate contract signed by the account of a key export, and waits for it
 * to be final. A refusal is a transaction
 * too: it stays on chain, with its code.
 */
export function mandateCaller(endpoint: string = TESTNET_GRPC) {
  const url = new URL(endpoint);
  const client = new ConcordiumGRPCNodeClient(
    url.hostname,
    Number(url.port || 20000),
    url.protocol === "https:" ? credentials.createSsl() : credentials.createInsecure(),
  );
  return async (
    keyExport: string,
    contract: string,
    entrypoint: MandateEntrypoint,
    parameter: object,
  ): Promise<MandateCall> => {
    const account = readKeyExport(keyExport);
    const sender = AccountAddress.fromBase58(account.address);
    const { index, subindex } = parseContractAddress(contract);
    const energy = Energy.create(MANDATE_ENERGY);
    const transaction = Transaction.updateContract(
      {
        amount: CcdAmount.zero(),
        address: ContractAddress.create(index, subindex),
        receiveName: ReceiveName.fromString(`${MANDATE_CONTRACT_NAME}.${entrypoint}`),
        message: serializeTypeValue(parameter, schemaBytes(MANDATE_PARAMETER_SCHEMAS[entrypoint])),
      },
      energy,
    )
      .addMetadata({
        sender,
        nonce: (await client.getNextAccountNonce(sender)).nonce,
        expiry: TransactionExpiry.futureMinutes(5),
      })
      .build();
    const hash = await client.sendTransaction(
      await Transaction.signAndFinalize(transaction, buildAccountSigner(account)),
    );
    const { summary } = await client.waitForTransactionFinalization(hash);
    const txHash = TransactionHash.toHexString(hash);
    // Read loosely: the SDK marks what a newer node may send as unknown.
    const outcome = summary as {
      transactionType?: string;
      rejectReason?: { tag?: string; rejectReason?: number } | null;
      events?: ({ tag?: string; events?: ContractEvent.Type[] } | null)[];
    };
    if (outcome.transactionType === TransactionKindString.Failed) {
      const reason = outcome.rejectReason;
      return {
        txHash,
        rejectCode:
          reason?.tag === "RejectedReceive" && typeof reason.rejectReason === "number"
            ? mandateErrorName(reason.rejectReason)
            : (reason?.tag ?? "Rejected"),
        events: [],
      };
    }
    const events = (outcome.events ?? [])
      .filter((e) => e?.tag === "Updated")
      .flatMap((e) => e?.events ?? [])
      .map((e) => readMandateEvent(ContractEvent.toBuffer(e)));
    return { txHash, rejectCode: null, events };
  };
}
