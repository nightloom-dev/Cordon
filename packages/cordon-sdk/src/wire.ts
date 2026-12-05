/**
 * Cordon's wire formats (TECH_SPEC.md, section 3.4): the hash of a payment requirement, the
 * challenge a presentation is bound to, and the x402 headers. Nothing here needs the chain's
 * SDK, so a page can use it; the memo, which does, is in `memo.ts`.
 */
import type { PaymentPayload, PaymentRequired, PaymentRequirement } from "./types.ts";

const encoder = new TextEncoder();

export function toHex(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function fromHex(hex: string): Uint8Array {
  if (!/^([0-9a-fA-F]{2})*$/.test(hex)) {
    throw new TypeError("not hex");
  }
  return Uint8Array.from(hex.match(/../g) ?? [], (byte) => Number.parseInt(byte, 16));
}

export async function sha256(data: Uint8Array | string): Promise<Uint8Array> {
  const bytes = typeof data === "string" ? encoder.encode(data) : data;
  return new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource));
}

/** JSON with every object's keys sorted and no whitespace: the same bytes for the same value. */
export function canonicalJson(value: unknown): string {
  if (Array.isArray(value)) {
    return `[${value.map(canonicalJson).join(",")}]`;
  }
  if (value !== null && typeof value === "object") {
    const entries = Object.entries(value)
      .filter(([, v]) => v !== undefined)
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    return `{${entries.map(([k, v]) => `${JSON.stringify(k)}:${canonicalJson(v)}`).join(",")}}`;
  }
  return JSON.stringify(value);
}

/** `reqHash`: SHA-256 of the requirement's canonical JSON. It ties a payment to what was asked. */
export function requirementHash(requirement: PaymentRequirement): Promise<Uint8Array> {
  return sha256(canonicalJson(requirement));
}

/**
 * The challenge a presentation answers: it names the merchant, the payee, the amount and the
 * merchant's nonce, so a presentation made for one order proves nothing for another.
 */
export function zkChallenge(input: {
  readonly merchantOrigin: string;
  readonly payTo: string;
  readonly amount: string;
  readonly asset: string;
  readonly challengeNonce: string;
}): Promise<Uint8Array> {
  const { merchantOrigin, payTo, amount, asset, challengeNonce } = input;
  return sha256(`cordon:zkp:v1|${merchantOrigin}|${payTo}|${amount}|${asset}|${challengeNonce}`);
}

/** The header a client pays with. `X-PAYMENT` is the name x402 version 1 used; both are read. */
export const PAYMENT_HEADER = "PAYMENT-SIGNATURE";
export const LEGACY_PAYMENT_HEADER = "X-PAYMENT";
/** The header a 402 repeats its body in, and the one a paid response reports settlement in. */
export const PAYMENT_REQUIRED_HEADER = "PAYMENT-REQUIRED";
export const PAYMENT_RESPONSE_HEADER = "PAYMENT-RESPONSE";

function toBase64(text: string): string {
  return btoa(String.fromCharCode(...encoder.encode(text)));
}

function fromBase64(base64: string): string {
  return new TextDecoder().decode(Uint8Array.from(atob(base64), (c) => c.charCodeAt(0)));
}

/** A value as an x402 header: base64 of its JSON. */
export function encodeHeader(value: PaymentPayload | PaymentRequired | object): string {
  return toBase64(JSON.stringify(value));
}

/** Reads an x402 header; throws `TypeError` for one that is not base64 of JSON. */
export function decodeHeader<T>(header: string): T {
  try {
    return JSON.parse(fromBase64(header)) as T;
  } catch {
    throw new TypeError("the payment header is not base64 of JSON");
  }
}

/** A fresh identifier of `bytes` random bytes, in hex. */
export function randomHex(bytes: number): string {
  return toHex(crypto.getRandomValues(new Uint8Array(bytes)));
}

/** Atomic units as a number of the token for people: `"12000000"` with 6 decimals is `"12.00"`. */
export function formatAmount(atomic: string | bigint, decimals = 6, fraction = 2): string {
  const value = BigInt(atomic);
  const unit = 10n ** BigInt(decimals);
  const cents = ((value % unit) * 10n ** BigInt(fraction)) / unit;
  return `${value / unit}.${cents.toString().padStart(fraction, "0")}`;
}
