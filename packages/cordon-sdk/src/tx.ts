/**
 * The payment transaction (TECH_SPEC.md, sections 3.1 and 3.4): one transfer of a
 * protocol-level token from the lock account, in a sponsored (version 1) transaction that
 * needs two of the account's keys. The agent signs with its key (index 2); the Guardian adds
 * its own (index 3) once the mandate allows the payment; the facilitator signs as sponsor.
 *
 * The JSON is `@concordium/web-sdk`'s own (`Transaction.toJSON`), as in the official x402
 * scheme for Concordium, so any facilitator that follows the scheme reads it.
 */
import {
  AccountAddress,
  buildAccountSigner,
  Cbor,
  CborAccountAddress,
  parseTokenUpdatePayload,
  SequenceNumber,
  TokenAmount,
  TokenId,
  type TokenOperation,
  TokenOperationType,
  TransactionExpiry,
} from "@concordium/web-sdk";
import { AccountTransactionV1, Transaction } from "@concordium/web-sdk/transactions";
import { type CordonMemo, decodeMemo, encodeMemo } from "./memo.ts";
import type { SignedTransactionJson } from "./types.ts";
import { toHex } from "./wire.ts";

/** The lock account's keys, by their index in its only credential (TECH_SPEC.md, 3.1). */
export const KEY_INDEX = { principal: 0, recovery: 1, agent: 2, guardian: 3 } as const;
/** How many of them a transaction of the lock account needs. */
export const LOCK_THRESHOLD = 2;

export interface PaymentTransactionInput {
  readonly lockAccount: string;
  /** The lock account's next nonce, from the node. */
  readonly nonce: bigint;
  /** Unix seconds after which the node refuses the transaction. */
  readonly expiry: number;
  /** The account that pays the fee: `extra.feePayer` of the requirement. */
  readonly sponsor: string;
  readonly payTo: string;
  /** Atomic units. */
  readonly amount: string;
  readonly tokenId: string;
  readonly decimals: number;
  readonly memo: CordonMemo;
}

type Signable = Transaction.Signable;
type SignableV1 = Extract<Signable, { version: 1 }>;

/** The unsigned payment. Throws for an address that is not one. */
export function buildPayment(input: PaymentTransactionInput): Signable {
  const transfer: TokenOperation = {
    [TokenOperationType.Transfer]: {
      amount: TokenAmount.create(BigInt(input.amount), input.decimals),
      recipient: CborAccountAddress.fromAccountAddress(AccountAddress.fromBase58(input.payTo)),
      memo: encodeMemo(input.memo),
    },
  };
  return Transaction.tokenUpdate({
    tokenId: TokenId.fromString(input.tokenId),
    operations: Cbor.encode([transfer]),
  })
    .addMetadata({
      sender: AccountAddress.fromBase58(input.lockAccount),
      nonce: SequenceNumber.create(input.nonce),
      expiry: TransactionExpiry.fromEpochSeconds(input.expiry),
    })
    .addMultiSig(LOCK_THRESHOLD)
    .addSponsor(AccountAddress.fromBase58(input.sponsor), 1)
    .build();
}

/** The SDK adds signatures in place; a copy keeps the caller's transaction as it was. */
function copy<T extends Signable>(transaction: T): T {
  return transaction.version === 1
    ? { ...transaction, signatures: structuredClone(transaction.signatures) }
    : { ...transaction, signature: structuredClone(transaction.signature) };
}

/**
 * The transaction with the signature of the key at `keyIndex` added; `privateKeyHex` is that
 * key's. The transaction given is left as it was.
 */
export function signWithKey(
  transaction: Signable,
  keyIndex: number,
  privateKeyHex: string,
): Promise<Signable> {
  return Transaction.sign(
    copy(transaction),
    buildAccountSigner({ 0: { [keyIndex]: privateKeyHex } }),
  );
}

/** JSON has no bigint: the SDK's are small enough to be numbers here. */
function plain(value: unknown): unknown {
  if (typeof value === "bigint") {
    return Number(value);
  }
  if (Array.isArray(value)) {
    return value.map(plain);
  }
  if (value !== null && typeof value === "object") {
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, plain(v)]));
  }
  return value;
}

export function toWire(transaction: Signable): SignedTransactionJson {
  return plain(Transaction.toJSON(transaction)) as SignedTransactionJson;
}

/** Throws for JSON that is not a sponsored version 1 transaction. */
export function fromWire(json: SignedTransactionJson): SignableV1 {
  const transaction = Transaction.signableFromJSON(json);
  if (transaction.version !== 1 || transaction.header.sponsor === undefined) {
    throw new TypeError("not a sponsored version 1 transaction");
  }
  return transaction;
}

/** The 32 bytes every signer signs: SHA-256 of the header and the payload. */
export function signDigest(transaction: Signable): Uint8Array {
  if (transaction.version !== 1) {
    throw new TypeError("not a version 1 transaction");
  }
  return AccountTransactionV1.signDigest(Transaction.preFinalized(transaction));
}

/** Adds sender signatures made elsewhere: the Guardian's co-signature. */
export function withSenderSignatures(
  transaction: Signable,
  signatures: SignedTransactionJson["signatures"]["sender"],
): Signable {
  return Transaction.addSignature(
    copy(transaction),
    signatures as Record<number, Record<number, string>>,
  );
}

/** What a payment transaction does, read back from its bytes: what the Guardian checks. */
export interface PaymentFacts {
  readonly sender: string;
  readonly sponsor: string;
  readonly nonce: bigint;
  readonly expiry: number;
  readonly tokenId: string;
  readonly payTo: string;
  readonly amount: string;
  readonly decimals: number;
  readonly memo: CordonMemo;
  readonly digestHex: string;
}

/**
 * Reads a payment back. Throws `TypeError` for anything but a sponsored token update with
 * exactly one transfer that carries a Cordon memo: no other transaction is a payment.
 */
export function readPayment(json: SignedTransactionJson): PaymentFacts {
  const transaction = fromWire(json);
  const { payload, header } = transaction;
  if (!("operations" in payload) || !("tokenId" in payload)) {
    throw new TypeError("not a token update");
  }
  const { operations } = parseTokenUpdatePayload(
    payload as Parameters<typeof parseTokenUpdatePayload>[0],
  );
  const [only] = operations;
  const transfer =
    operations.length === 1 && only !== undefined && TokenOperationType.Transfer in only
      ? (only as Extract<TokenOperation, { transfer: unknown }>).transfer
      : undefined;
  if (transfer === undefined || transfer.memo === undefined) {
    throw new TypeError("not exactly one transfer with a memo");
  }
  const recipient = transfer.recipient as CborAccountAddress.Type;
  return {
    sender: header.sender.address,
    sponsor: (header.sponsor as { account: AccountAddress.Type }).account.address,
    nonce: header.nonce.value,
    expiry: Number(header.expiry.expiryEpochSeconds),
    tokenId: (payload as { tokenId: TokenId.Type }).tokenId.toString(),
    payTo: recipient.address.address,
    amount: transfer.amount.value.toString(),
    decimals: transfer.amount.decimals,
    memo: decodeMemo(transfer.memo),
    digestHex: toHex(signDigest(transaction)),
  };
}
