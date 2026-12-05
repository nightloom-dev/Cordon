import { GeistMono } from "geist/font/mono";
import { GeistSans } from "geist/font/sans";
import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "Cordon: allowances for AI agents",
  description: "Give an AI agent a budget it cannot exceed, and take it back in one click.",
};

export const viewport: Viewport = { themeColor: "#0c0708", colorScheme: "dark" };

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en" className={`${GeistSans.variable} ${GeistMono.variable}`}>
      <body className="min-h-dvh font-sans antialiased">
        <div aria-hidden="true" className="atmosphere" />
        {children}
      </body>
    </html>
  );
}
