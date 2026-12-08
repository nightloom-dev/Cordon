import type { NextConfig } from "next";

const config: NextConfig = {
  // CI builds static files for Vercel (.github/workflows/deploy-dashboard.yml); `next dev` stays as it was.
  ...(process.env["STATIC_EXPORT"] ? { output: "export" as const } : {}),
  // The SDK is TypeScript source in the workspace: no build step in between.
  transpilePackages: ["@cordon/sdk"],
  // The page is filmed for the demo: no development badge in its corner.
  devIndicators: false,
};

export default config;
