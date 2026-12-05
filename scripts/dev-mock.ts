/**
 * Serves the demo on the mock backend: the Guardian stand-in on :4001, the facilitator
 * stand-in on :4002 and the merchants on :4010. Nothing here touches a chain.
 */
import { serve } from "@hono/node-server";
import { mockStack } from "./stack.ts";

const { mock, merchants } = await mockStack();
serve({ fetch: (request) => mock.handle(request), port: 4001 });
serve({ fetch: (request) => mock.handle(request), port: 4002 });
serve({ fetch: merchants.fetch, port: 4010 });
console.log("mock guardian :4001, mock facilitator :4002, merchants :4010 (nothing is on chain)");
