/** What needs Node: the Concordium node's gRPC API. Kept out of the browser's bundle. */
import { AccountAddress } from "@concordium/web-sdk";
import { ConcordiumGRPCNodeClient, credentials } from "@concordium/web-sdk/nodejs";
import type { GuardianClient } from "./client.ts";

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
