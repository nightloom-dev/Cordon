/**
 * The whole demo in one process, on the mock backend: the Guardian and facilitator stand-in,
 * the merchants, and a `fetch` that reaches each without a socket. The end-to-end demo and
 * the development server both start from it.
 */
import { createMerchants, loadRegistry, registeredCard, registryEntries } from "@cordon/merchants";
import { FacilitatorClient, GuardianClient } from "@cordon/sdk";
import { MockCordon } from "@cordon/sdk/mock";

/** Where the mock answers when nothing listens: a name, never resolved. */
export const MOCK_URL = "http://cordon-backend.invalid";

export async function mockStack(now?: () => number) {
  const registry = loadRegistry();
  const reach: typeof fetch = async (input, init) => {
    const request = new Request(input, init);
    return new URL(request.url).origin === registry.origin
      ? merchants.fetch(request)
      : mock.handle(request);
  };
  const mock = new MockCordon({
    registry: await registryEntries(registry, (slug) => registeredCard(registry, slug)),
    fetch: reach,
    ...(now === undefined ? {} : { now }),
  });
  const guardian = new GuardianClient({ baseUrl: MOCK_URL, fetch: reach });
  const facilitator = new FacilitatorClient({ baseUrl: MOCK_URL, fetch: reach });
  const merchants = createMerchants({
    registry,
    guardian,
    facilitator,
    ...(now === undefined ? {} : { now }),
  });
  return { registry, mock, merchants, guardian, facilitator, fetch: reach };
}
