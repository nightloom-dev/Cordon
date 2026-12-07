/**
 * Where the site points outside itself. A value left empty is not known yet, and whatever
 * would show it is left out of the page: a button, a row, a whole section. Nothing here is
 * ever guessed: a link is put in once the thing it leads to exists.
 */
export interface Site {
  /** The site's own public address, with its scheme and no slash at the end. */
  readonly url: string;
  readonly github: string;
  /** The page of the hackathon the build was made for. */
  readonly hackathon: string;
  /** The demo video, three minutes at most. */
  readonly video: string;
  /** Pages of a Concordium testnet explorer, one for each part of the run. */
  readonly testnet: {
    /** The lock account: four keys, a threshold of two, EUDemo and 0 CCD. */
    readonly lockAccount: string;
    /** The mandate contract and its transactions, the rejected `sub_delegate` among them. */
    readonly mandateContract: string;
    /** The CIS-4 registry of delegation credentials: one registered, one revoked. */
    readonly credentialRegistry: string;
    /** The agent in the CIS-8004 registry, its wallet set to the lock account. */
    readonly agentRegistration: string;
    /** The Solana sub-agent, its key bound through CIS-8. */
    readonly subAgentRegistration: string;
    /** Merchant A and Merchant B in the CIS-8004 registry. */
    readonly merchantRegistrations: string;
    /** A sponsored payment: two sender signatures and the mandate memo. */
    readonly sponsoredPayment: string;
    /** The `register_data` transaction that anchors the consent record. */
    readonly consentRecord: string;
    /** A `register_data` transaction that anchors a root of the audit log. */
    readonly auditRoot: string;
  };
}

export const SITE: Site = {
  url: "",
  github: "https://github.com/nightloom-dev/Cordon",
  hackathon: "https://www.encodeclub.com/programmes/concordium-trusted-agents-hackathon",
  video: "",
  testnet: {
    lockAccount: "",
    mandateContract: "",
    credentialRegistry: "",
    agentRegistration: "",
    subAgentRegistration: "",
    merchantRegistrations: "",
    sponsoredPayment: "",
    consentRecord: "",
    auditRoot: "",
  },
};

/** A file of the repository, as GitHub shows it on the main branch. */
export function source(path: string): string {
  return `${SITE.github}/blob/main/${path}`;
}

/** True once a link has been filled in. */
export function known(link: string): boolean {
  return link.trim() !== "";
}

/** True once any part of the run can be looked up on a testnet explorer. */
export const ON_TESTNET: boolean = Object.values(SITE.testnet).some(known);
