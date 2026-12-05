"use client";

import { Bot, CreditCard, LoaderCircle, PlugZap, ScrollText } from "lucide-react";
import { type KeyboardEvent, useEffect, useState } from "react";
import { Agents } from "@/components/Agents";
import { Allowance } from "@/components/Allowance";
import { Audit } from "@/components/Audit";
import { Overview } from "@/components/Overview";
import { Toasts } from "@/components/Toasts";
import { cx, Logo } from "@/components/ui";
import { type CordonState, flatten, useCordon } from "@/lib/cordon";

const TABS = [
  {
    id: "allowance",
    name: "Allowance",
    icon: CreditCard,
    title: ["An allowance,", "not a wallet."],
    text: "Set what your agent may spend and where. The money stays on your own account, and no single key can move it.",
  },
  {
    id: "agents",
    name: "Agents",
    icon: Bot,
    title: ["Publish the key.", "The money stays."],
    text: "Your agent's private key is on this screen for anyone to take. See what it can do alone, who spends under your allowance, and stop a whole branch with one button.",
  },
  {
    id: "audit",
    name: "Audit",
    icon: ScrollText,
    title: ["Every decision,", "on the record."],
    text: "Allowed or refused, each decision is written to a hash-chained log and batched under a Merkle root. Check any entry yourself, here in the browser.",
  },
] as const;

type TabId = (typeof TABS)[number]["id"];

const isTab = (id: string): id is TabId => TABS.some((tab) => tab.id === id);

/** Where the page stands with its backend. A phone has no room for it beside the tabs. */
function Status({ cordon }: { cordon: CordonState }) {
  const chip =
    "ml-auto flex h-8 shrink-0 items-center gap-2 rounded-full border px-3 font-medium text-xs max-sm:hidden";
  if (cordon.error !== null) {
    return (
      <span className={cx(chip, "border-red-500/40 bg-red-500/10 text-red-300")}>
        <PlugZap aria-hidden="true" className="size-3.5" />
        Service unreachable
      </span>
    );
  }
  if (cordon.health === null) {
    return (
      <span className={cx(chip, "border-white/10 bg-white/[0.04] text-ink-300")}>
        <LoaderCircle aria-hidden="true" className="size-3.5 animate-spin" />
        Connecting
      </span>
    );
  }
  if (cordon.health.mock === true) {
    return (
      <span
        title="Demo backend: nothing here is on a chain"
        className={cx(chip, "border-amber-400/30 bg-amber-400/10 text-amber-200")}
      >
        <span aria-hidden="true" className="size-1.5 rounded-full bg-amber-300" />
        <span>
          Demo backend<span className="max-md:sr-only">: nothing here is on a chain</span>
        </span>
      </span>
    );
  }
  return (
    <span className={cx(chip, "border-emerald-400/25 bg-emerald-400/10 text-emerald-200")}>
      <span
        aria-hidden="true"
        className="size-1.5 animate-beat rounded-full bg-emerald-300 text-emerald-300/60"
      />
      Concordium testnet
    </span>
  );
}

function Loading() {
  return (
    <div aria-busy="true" className="space-y-6">
      <div className="skeleton h-28 rounded-3xl" />
      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_400px]">
        <div className="skeleton h-96 rounded-3xl" />
        <div className="skeleton h-64 rounded-3xl" />
      </div>
    </div>
  );
}

export default function Page() {
  const cordon = useCordon();
  const [tab, setTab] = useState<TabId>("allowance");

  // The section is in the address, so a reload or a link lands where it was.
  useEffect(() => {
    const read = () => {
      const id = window.location.hash.slice(1);
      if (isTab(id)) {
        setTab(id);
      }
    };
    // A section opened by its address starts at its top, as one opened by its tab does.
    const follow = () => {
      read();
      window.scrollTo({ top: 0 });
    };
    read();
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  }, []);

  const open = (id: TabId) => {
    setTab(id);
    window.history.replaceState(null, "", `#${id}`);
    window.scrollTo({ top: 0 });
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (step === 0) {
      return;
    }
    const at = TABS.findIndex((each) => each.id === tab);
    const next = TABS[(at + step + TABS.length) % TABS.length];
    if (next !== undefined) {
      open(next.id);
      document.getElementById(`tab-${next.id}`)?.focus();
    }
  };

  const root = cordon.roots.at(-1);
  const waiting = (root === undefined ? [] : flatten(root))
    .flatMap((mandate) => cordon.details.get(mandate.id)?.pendingConsents ?? [])
    .filter((consent) => !consent.approved).length;
  const current = TABS.find((each) => each.id === tab) ?? TABS[0];
  const loading = cordon.health === null && cordon.error === null;

  return (
    <>
      <header className="sticky top-0 z-30 bg-ink-950/75 backdrop-blur-xl">
        <div className="mx-auto flex h-16 max-w-6xl items-center gap-3 px-4 sm:gap-5 sm:px-8">
          <button
            type="button"
            onClick={() => open("allowance")}
            className="flex shrink-0 items-center gap-2.5 rounded-lg focus-visible:outline-2 focus-visible:outline-red-400 focus-visible:outline-offset-4"
          >
            <span aria-hidden="true">
              <Logo />
            </span>
            <span className="font-semibold text-[17px] text-ink-50 tracking-tight max-sm:sr-only">
              Cordon
            </span>
          </button>
          <div
            role="tablist"
            aria-label="Sections"
            onKeyDown={onKeyDown}
            className="flex h-full items-stretch sm:ml-3"
          >
            {TABS.map(({ id, name, icon: Icon }) => {
              const selected = id === tab;
              const count = id === "agents" ? waiting : id === "audit" ? cordon.entries.length : 0;
              return (
                <button
                  key={id}
                  id={`tab-${id}`}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  aria-controls="panel"
                  tabIndex={selected ? 0 : -1}
                  onClick={() => open(id)}
                  className={cx(
                    "relative flex items-center gap-2 px-2.5 font-medium text-sm transition focus-visible:outline-2 focus-visible:outline-red-400 focus-visible:-outline-offset-4 sm:px-4",
                    selected ? "text-ink-50" : "text-ink-400 hover:text-ink-100",
                  )}
                >
                  <Icon
                    aria-hidden="true"
                    className={cx("size-4", selected ? "text-red-400" : "")}
                  />
                  {name}
                  {count === 0 ? null : (
                    <span
                      className={cx(
                        "rounded-full px-1.5 py-px text-[10px] tabular-nums",
                        id === "agents"
                          ? "bg-amber-400 font-bold text-ink-950"
                          : "bg-white/[0.08] text-ink-300",
                      )}
                    >
                      {count}
                    </span>
                  )}
                  {selected ? (
                    <span
                      aria-hidden="true"
                      className="absolute inset-x-3 bottom-0 h-0.5 rounded-full bg-red-500 shadow-[0_0_14px_2px_rgb(251_44_54/0.75)]"
                    />
                  ) : null}
                </button>
              );
            })}
          </div>
          <Status cordon={cordon} />
        </div>
        {/* The line nothing crosses. */}
        <div
          aria-hidden="true"
          className="h-px bg-linear-to-r from-transparent via-red-500/70 to-transparent"
        />
        {/* Where the header has no room for it, the same is said in full below it. */}
        {cordon.health?.mock === true ? (
          <p className="border-amber-400/20 border-b bg-amber-400/10 px-4 py-1.5 text-center text-[11px] text-amber-200 md:hidden">
            Demo backend: nothing here is on a chain
          </p>
        ) : null}
      </header>

      <main className="mx-auto max-w-6xl px-4 pt-10 pb-28 sm:px-8 sm:pt-14">
        <div key={`head-${tab}`} className="mb-8 max-w-2xl animate-rise sm:mb-10">
          <h1 className="font-semibold text-[34px] text-ink-50 leading-[1.05] tracking-[-0.035em] sm:text-[46px]">
            {current.title[0]} <span className="inline-block text-red-500">{current.title[1]}</span>
          </h1>
          <p className="mt-4 text-[15px] text-ink-300 leading-relaxed sm:text-base">
            {current.text}
          </p>
        </div>

        {cordon.error === null ? null : (
          <div
            role="alert"
            className="lit mb-6 flex items-start gap-4 rounded-3xl border border-red-500/40 bg-red-950/40 p-5"
          >
            <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-red-600 text-white">
              <PlugZap aria-hidden="true" className="size-5" />
            </span>
            <div className="min-w-0">
              <p className="font-semibold text-ink-50">The Cordon service cannot be reached</p>
              <p className="mt-0.5 break-words text-red-200/80 text-sm">{cordon.error}</p>
              <p className="mt-1 text-ink-400 text-xs">This page keeps trying on its own.</p>
            </div>
          </div>
        )}

        {loading ? (
          <Loading />
        ) : (
          <div
            id="panel"
            role="tabpanel"
            aria-labelledby={`tab-${tab}`}
            key={`panel-${tab}`}
            className="animate-rise [animation-delay:60ms]"
          >
            <Overview cordon={cordon} open={open} />
            {tab === "allowance" ? (
              <Allowance cordon={cordon} onIssued={() => open("agents")} />
            ) : null}
            {tab === "agents" ? <Agents cordon={cordon} setUp={() => open("allowance")} /> : null}
            {tab === "audit" ? <Audit cordon={cordon} /> : null}
          </div>
        )}
      </main>

      <footer className="mx-auto flex max-w-6xl flex-wrap items-center gap-x-6 gap-y-2 px-4 pb-10 text-ink-400 text-xs sm:px-8">
        <span className="flex items-center gap-2">
          <span aria-hidden="true">
            <Logo size={14} />
          </span>
          Cordon
        </span>
        <span>One account, four keys, two to sign</span>
        <span>Fees are sponsored: the account holds no CCD</span>
        <a
          href="https://github.com/nightloom-dev/Cordon"
          target="_blank"
          rel="noreferrer"
          className="ml-auto text-ink-400 underline decoration-white/20 underline-offset-4 hover:text-ink-100"
        >
          Source on GitHub
        </a>
      </footer>

      <Toasts entries={cordon.entries} ready={cordon.health !== null} />
    </>
  );
}
