"use client";

import { type KeyboardEvent, useEffect, useState } from "react";
import { Agents } from "@/components/Agents";
import { Allowance } from "@/components/Allowance";
import { Audit } from "@/components/Audit";
import { Counter, Overview } from "@/components/Overview";
import { SessionBar } from "@/components/Session";
import { Toasts } from "@/components/Toasts";
import { cx, Lamp, Logo } from "@/components/ui";
import { type CordonState, flatten, useCordon } from "@/lib/cordon";

const TABS = [
  {
    id: "allowance",
    name: "Allowance",
    title: "Your allowance",
    text: "Confirm who you are once, then set what your agent may spend and where. The money stays on your own account, and a payment needs two of its four keys.",
  },
  {
    id: "agents",
    name: "Agents",
    title: "Agents and their key",
    text: "Your agent's private key is published below. Try to steal with it, approve a purchase that waits for you, hand part of the budget to another agent, or stop a whole branch.",
  },
  {
    id: "audit",
    name: "Audit",
    title: "Audit log",
    text: "Every request your agents made, paid or refused, with who refused it and why. Anchor a batch on chain, then check any entry's proof here in the browser.",
  },
] as const;

type TabId = (typeof TABS)[number]["id"];

const isTab = (id: string): id is TabId => TABS.some((tab) => tab.id === id);

const MOCK = "Demo backend: nothing here is on a chain";

/** Where the page stands with its backend. A phone has no room for it beside the tabs. */
function Status({ cordon }: { cordon: CordonState }) {
  const line =
    "caps ml-auto flex shrink-0 items-center gap-[9px] text-[14px] tracking-[0.1em] max-sm:hidden";
  if (cordon.error !== null) {
    return (
      <span className={cx(line, "text-ivory")}>
        <Lamp state="off" />
        Service unreachable
      </span>
    );
  }
  if (cordon.health === null) {
    return (
      <span className={cx(line, "text-steel")}>
        <Lamp state="wait" />
        Connecting
      </span>
    );
  }
  if (cordon.health.mock === true) {
    // Below this width the same is said in a line of its own under the header.
    return (
      <span className={cx(line, "text-steel max-lg:hidden")}>
        <Lamp state="off" />
        {MOCK}
      </span>
    );
  }
  return (
    <span className={cx(line, "text-steel")}>
      <Lamp state="yours" />
      Concordium testnet
    </span>
  );
}

function Loading() {
  return (
    <div aria-busy="true" className="wrap mt-10 animate-pulse space-y-7">
      <span className="sr-only">Reading the allowance</span>
      <div className="h-[92px] rounded-[3px] border border-line bg-panel" />
      <div className="h-96 rounded-[3px] border border-line bg-panel" />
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
      <header className="sticky top-0 z-30 border-line border-b bg-ground">
        <div className="wrap flex items-center gap-x-4 sm:gap-x-11">
          <a
            href="/"
            className="flex shrink-0 items-center gap-3 py-3.5 focus-visible:outline-2 focus-visible:outline-brass focus-visible:outline-offset-4"
          >
            <span aria-hidden="true">
              <Logo />
            </span>
            <span className="caps font-bold text-[23px] text-ivory leading-none tracking-[0.14em] max-sm:sr-only">
              Cordon
            </span>
          </a>
          <div
            role="tablist"
            aria-label="Sections"
            onKeyDown={onKeyDown}
            className="flex items-stretch gap-x-[18px] self-stretch overflow-x-auto sm:gap-x-8"
          >
            {TABS.map(({ id, name }) => {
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
                    "caps flex items-center gap-[9px] text-[15px] tracking-[0.1em] transition-colors focus-visible:outline-2 focus-visible:outline-brass focus-visible:-outline-offset-2 sm:text-[16px]",
                    // The section the page is on is underlined in ivory, on the header's own edge.
                    selected
                      ? "text-ivory shadow-[inset_0_-2px_0_var(--color-ivory)]"
                      : "text-steel hover:text-ivory",
                  )}
                >
                  {name}
                  {count === 0 ? null : (
                    <span
                      className={cx(
                        "rounded-xs font-mono text-[11px] tabular-nums tracking-normal",
                        // Brass, and filled: something waits for the principal there.
                        id === "agents"
                          ? "bg-brass px-1.5 py-0.5 font-bold text-ground"
                          : "border border-rule px-[5px] py-px font-normal text-steel",
                      )}
                    >
                      {count}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
          <Status cordon={cordon} />
        </div>
        {/* Where the header has no room for it, the same is said in full below it. */}
        {cordon.health?.mock === true ? (
          <p className="caps border-line border-t px-4 py-1.5 text-center text-[12px] text-steel tracking-[0.1em] lg:hidden">
            {MOCK}
          </p>
        ) : null}
      </header>

      <main className="pb-[88px]">
        <section className="wrap pt-[clamp(28px,4vw,52px)]">
          <div className="flex flex-wrap items-end justify-between gap-x-12 gap-y-7">
            <div className="min-w-0 max-w-[680px]">
              <h1
                key={`title-${tab}`}
                className="animate-rise font-cond font-semibold text-[clamp(40px,5.4vw,68px)] text-ivory uppercase leading-[0.95] tracking-[0.005em]"
              >
                {current.title}
              </h1>
              <p
                key={`text-${tab}`}
                className="mt-4 animate-rise text-pretty text-[17px] text-steel leading-[1.55]"
              >
                {current.text}
              </p>
            </div>
            <Counter cordon={cordon} open={() => open("audit")} />
          </div>
        </section>

        {cordon.error === null ? null : (
          <div className="wrap mt-10">
            <div role="alert" className="rounded-[3px] border border-ivory px-5 py-4 sm:px-6">
              <p className="caps text-[20px] text-ivory tracking-[0.04em]">
                The Cordon service cannot be reached
              </p>
              <p className="mt-1 break-words font-mono text-[12px] text-steel">{cordon.error}</p>
              <p className="mt-2 text-[13px] text-steel">This page keeps trying on its own.</p>
            </div>
          </div>
        )}

        <SessionBar cordon={cordon} onStarted={() => open("agents")} />

        {loading ? (
          <Loading />
        ) : (
          <div
            id="panel"
            role="tabpanel"
            aria-labelledby={`tab-${tab}`}
            key={`panel-${tab}`}
            className="wrap animate-rise [animation-delay:60ms]"
          >
            {/* The allowance in figures, once: where its agents are. */}
            {tab === "agents" ? <Overview cordon={cordon} /> : null}
            {tab === "allowance" ? (
              <Allowance cordon={cordon} onIssued={() => open("agents")} />
            ) : null}
            {tab === "agents" ? (
              <Agents
                cordon={cordon}
                setUp={() => open("allowance")}
                openAudit={() => open("audit")}
              />
            ) : null}
            {tab === "audit" ? <Audit cordon={cordon} openAgents={() => open("agents")} /> : null}
          </div>
        )}
      </main>

      <footer className="border-line border-t">
        <div className="wrap flex flex-wrap items-center gap-x-7 gap-y-2 pt-[18px] pb-7 text-[13px] text-steel">
          <span className="caps flex items-center gap-[9px] font-bold text-[15px] text-ivory tracking-[0.14em]">
            <span aria-hidden="true">
              <Logo size={16} />
            </span>
            Cordon
          </span>
          <span>One account, four keys, two to sign</span>
          <span>Fees are sponsored: the account holds no CCD</span>
          <a
            href="https://github.com/nightloom-dev/Cordon"
            target="_blank"
            rel="noreferrer"
            className="ml-auto inline-flex min-h-11 items-center text-ivory underline decoration-rule underline-offset-[3px] hover:text-brass hover:decoration-brass focus-visible:outline-2 focus-visible:outline-brass focus-visible:outline-offset-2"
          >
            Source on GitHub
          </a>
        </div>
      </footer>

      <Toasts entries={cordon.entries} ready={cordon.health !== null} />
    </>
  );
}
