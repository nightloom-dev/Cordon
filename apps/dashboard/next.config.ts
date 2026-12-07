import type { NextConfig } from "next";

const config: NextConfig = {
  // The SDK is TypeScript source in the workspace: no build step in between.
  transpilePackages: ["@cordon/sdk"],
  // The page is filmed for the demo: no development badge in its corner.
  devIndicators: false,
};

export default config;
