/** The memo a payment carries (TECH_SPEC.md, section 3.4), as CBOR. */
import { Cbor, CborMemo } from "@concordium/web-sdk";
import { toHex } from "./wire.ts";

/** What a payment's memo says: which mandate pays, for which requirement, under which decision. */
export interface CordonMemo {
  readonly mandateId: number;
  /** 32 bytes. */
  readonly reqHash: Uint8Array;
  /** 32 bytes, chosen by the payer before it signs: the Guardian's audit entry carries it. */
  readonly decisionId: Uint8Array;
}

const MEMO_VERSION = 1;

/** The memo as CBOR: a map with integer keys, `{0: version, 1: mandateId, 2: reqHash, 3: decisionId}`. */
export function encodeMemo(memo: CordonMemo): CborMemo.Type {
  if (memo.reqHash.length !== 32 || memo.decisionId.length !== 32) {
    throw new RangeError("reqHash and decisionId are 32 bytes each");
  }
  return CborMemo.fromAny(
    new Map<number, unknown>([
      [0, MEMO_VERSION],
      [1, memo.mandateId],
      [2, memo.reqHash],
      [3, memo.decisionId],
    ]),
  );
}

/** Reads a memo back; throws for one that is not Cordon's. */
export function decodeMemo(memo: CborMemo.Type | Uint8Array): CordonMemo {
  const decoded = Cbor.decode(
    Cbor.fromHexString(toHex(memo instanceof Uint8Array ? memo : memo.content)),
  ) as unknown;
  const get = (key: number): unknown =>
    decoded instanceof Map
      ? decoded.get(key)
      : (decoded as Record<string, unknown> | null)?.[String(key)];
  const [version, mandateId, reqHash, decisionId] = [0, 1, 2, 3].map(get);
  if (
    Number(version) !== MEMO_VERSION ||
    (typeof mandateId !== "number" && typeof mandateId !== "bigint") ||
    !(reqHash instanceof Uint8Array) ||
    !(decisionId instanceof Uint8Array) ||
    reqHash.length !== 32 ||
    decisionId.length !== 32
  ) {
    throw new TypeError("not a Cordon memo");
  }
  return { mandateId: Number(mandateId), reqHash, decisionId };
}
