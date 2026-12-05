import type { NextConfig } from "next";

const config: NextConfig = {
  // The SDK is TypeScript source in the workspace: no build step in between.
  transpilePackages: ["@cordon/sdk"],
};

export default config;
