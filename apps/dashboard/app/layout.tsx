import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";
import type { ReactNode } from "react";
import { known, SITE } from "@/lib/site";
import "./globals.css";

/*
 * The three faces of the page, kept beside it so that no build and no visit waits on another
 * host: Barlow for text, Barlow Condensed for what is stamped (headings, sums, labels) and
 * B612 Mono for counters, keys and codes. Their licences are in ./fonts.
 */
const barlow = localFont({
  src: [
    { path: "./fonts/barlow-latin-400-normal.woff2", weight: "400", style: "normal" },
    { path: "./fonts/barlow-latin-500-normal.woff2", weight: "500", style: "normal" },
    { path: "./fonts/barlow-latin-600-normal.woff2", weight: "600", style: "normal" },
  ],
  variable: "--font-barlow",
  display: "swap",
});
const barlowCondensed = localFont({
  src: [
    { path: "./fonts/barlow-condensed-latin-600-normal.woff2", weight: "600", style: "normal" },
    { path: "./fonts/barlow-condensed-latin-700-normal.woff2", weight: "700", style: "normal" },
  ],
  variable: "--font-barlow-condensed",
  display: "swap",
});
const b612Mono = localFont({
  src: [
    { path: "./fonts/b612-mono-latin-400-normal.woff2", weight: "400", style: "normal" },
    { path: "./fonts/b612-mono-latin-700-normal.woff2", weight: "700", style: "normal" },
  ],
  variable: "--font-b612-mono",
  display: "swap",
});

const TITLE = "Cordon: spending limits that hold even when your AI agent is hacked";
const DESCRIPTION =
  "Give an AI agent a budget in a euro stablecoin on Concordium. The money stays on your own Concordium account with four keys, two needed to sign: the agent holds one, and the second is given only to a payment your mandate allows.";

export const metadata: Metadata = {
  // A link in a preview needs the site's address: it is set once the site has one.
  ...(known(SITE.url) ? { metadataBase: new URL(SITE.url) } : {}),
  title: TITLE,
  description: DESCRIPTION,
  openGraph: {
    type: "website",
    siteName: "Cordon",
    title: TITLE,
    description: DESCRIPTION,
  },
  twitter: { card: "summary", title: TITLE, description: DESCRIPTION },
};

export const viewport: Viewport = { themeColor: "#101314", colorScheme: "dark" };

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html
      lang="en"
      className={`${barlow.variable} ${barlowCondensed.variable} ${b612Mono.variable}`}
    >
      <body className="min-h-dvh font-sans antialiased">{children}</body>
    </html>
  );
}
