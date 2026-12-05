"use client";

import { useState } from "react";
import { Agents } from "@/components/Agents";
import { Allowance } from "@/components/Allowance";
import { Audit } from "@/components/Audit";
import { useCordon } from "@/lib/cordon";

const TABS = ["Allowance", "Agents", "Audit"] as const;

export default function Page() {
  const cordon = useCordon();
  const [tab, setTab] = useState<(typeof TABS)[number]>("Allowance");
  return (
    <main className="mx-auto max-w-6xl px-6 py-8">
      <header className="mb-6 flex flex-wrap items-center gap-6">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Cordon</h1>
          <p className="text-sm text-stone-500">Allowances for AI agents</p>
        </div>
        <nav className="flex gap-1 rounded-xl bg-stone-200 p-1">
          {TABS.map((name) => (
            <button
              key={name}
              type="button"
              onClick={() => setTab(name)}
              className={`rounded-lg px-4 py-1.5 text-sm font-medium ${tab === name ? "bg-white shadow-sm" : "text-stone-600 hover:text-stone-900"}`}
            >
              {name}
            </button>
          ))}
        </nav>
        {cordon.health?.mock === true ? (
          <span className="ml-auto rounded-lg bg-amber-100 px-3 py-1.5 text-xs font-medium text-amber-900">
            Demo backend: nothing here is on a chain
          </span>
        ) : null}
      </header>
      {cordon.error === null ? null : (
        <p className="mb-6 rounded-xl border border-red-200 bg-red-50 p-4 text-sm text-red-800">
          The Cordon service cannot be reached: {cordon.error}
        </p>
      )}
      {tab === "Allowance" ? <Allowance cordon={cordon} onIssued={() => setTab("Agents")} /> : null}
      {tab === "Agents" ? <Agents cordon={cordon} /> : null}
      {tab === "Audit" ? <Audit cordon={cordon} /> : null}
    </main>
  );
}
