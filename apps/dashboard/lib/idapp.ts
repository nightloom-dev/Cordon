// The Concordium ID app, reached over WalletConnect the way Concordium's own
// `@concordium/verification-web-ui` reaches it: the page pairs with the app through a QR code,
// then sends it the verification request the Guardian anchored for that connection.

import type SignClient from "@walletconnect/sign-client";

const PROJECT_ID = process.env["NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID"] ?? "";

/** Whether this build can reach the ID app: WalletConnect needs a project id. */
export const idAppConfigured = PROJECT_ID !== "";

/** Concordium testnet as WalletConnect names it: `ccd:` and the genesis hash's first half. */
const CHAIN = "ccd:4221332d34e1694168c2a0c0b3fd0f27";
const METHOD = "request_verifiable_presentation_v1";

// What `@concordium/verification-web-ui` asks a wallet for, so the app sees the same proposal.
const NAMESPACES = {
  ccd: {
    methods: [
      "sign_and_send_transaction",
      "sign_message",
      "request_verifiable_presentation_v1",
      "request_verifiable_presentation",
    ],
    chains: [CHAIN],
    events: [
      "session_ping",
      "chain_changed",
      "accounts_changed",
      "account_disconnected",
      "session_event",
    ],
  },
};

const METADATA = {
  name: "Cordon",
  description: "Confirm who stands behind your agent's allowance",
};

let client: Promise<SignClient> | null = null;

function signClient(): Promise<SignClient> {
  client ??= import("@walletconnect/sign-client")
    .then(({ SignClient }) =>
      SignClient.init({
        projectId: PROJECT_ID,
        metadata: { ...METADATA, url: location.origin, icons: [`${location.origin}/icon.svg`] },
      }),
    )
    .catch((e: unknown) => {
      client = null;
      throw e;
    });
  return client;
}

export interface IdAppConnection {
  /** The WalletConnect topic: the Guardian binds the request to it. */
  readonly topic: string;
  /** Sends the anchored request; resolves with the app's presentation. */
  prove(request: unknown): Promise<unknown>;
  close(): Promise<void>;
}

export interface IdAppPairing {
  /** What the QR code holds, and the link that opens the app on this phone. */
  readonly link: string;
  /** Resolves once the person has scanned the code and the app has accepted. */
  readonly connected: Promise<IdAppConnection>;
}

export async function pairIdApp(): Promise<IdAppPairing> {
  const wc = await signClient();
  const { uri, approval } = await wc.connect({ requiredNamespaces: NAMESPACES });
  if (uri === undefined) {
    throw new Error("WalletConnect gave no pairing link.");
  }
  const connected = approval().then(
    ({ topic }): IdAppConnection => ({
      topic,
      prove: (request) =>
        wc.request({
          topic,
          chainId: CHAIN,
          request: {
            method: METHOD,
            params: {
              ...(request as object),
              metadata: {
                description: METADATA.description,
                appName: METADATA.name,
                url: location.origin,
                icons: [`${location.origin}/icon.svg`],
              },
            },
          },
        }),
      close: () =>
        wc
          .disconnect({ topic, reason: { code: 6000, message: "User disconnected" } })
          .catch(() => {}),
    }),
  );
  return { link: `concordiumidapp://wc?uri=${encodeURIComponent(uri)}`, connected };
}
