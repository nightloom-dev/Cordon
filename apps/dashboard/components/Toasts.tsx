"use client";

import type { AuditEntry } from "@cordon/sdk/browser";
import { Check, Hand, ShieldX } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { euros } from "@/lib/cordon";
import { reasonFor } from "@/lib/reasons";
import { cx } from "./ui";

const SHOWN_FOR = 5200;

/**
 * Decisions as they are made: each new entry of the log is shown for a few seconds, so a
 * purchase or an attack made elsewhere is seen here at once. Clicks pass through it.
 */
export function Toasts({ entries, ready }: { entries: readonly AuditEntry[]; ready: boolean }) {
  const [shown, setShown] = useState<readonly AuditEntry[]>([]);
  // The newest entry already seen; `null` until the log has been read once.
  const seen = useRef<number | null>(null);
  const timers = useRef(new Set<ReturnType<typeof setTimeout>>());

  useEffect(() => {
    const pending = timers.current;
    return () => {
      for (const timer of pending) {
        clearTimeout(timer);
      }
    };
  }, []);

  useEffect(() => {
    if (!ready) {
      return;
    }
    const newest = entries.reduce((max, entry) => Math.max(max, entry.seq), 0);
    const before = seen.current;
    seen.current = newest;
    // The first reading is history, and a log that went back is another log.
    if (before === null || newest <= before) {
      return;
    }
    const fresh = entries.filter((entry) => entry.seq > before).slice(0, 3);
    setShown((current) => [...fresh, ...current].slice(0, 4));
    // Each batch leaves on its own clock: the next reading of the log must not hold it back.
    const leaving = new Set(fresh.map((entry) => entry.seq));
    const timer = setTimeout(() => {
      timers.current.delete(timer);
      setShown((current) => current.filter((entry) => !leaving.has(entry.seq)));
    }, SHOWN_FOR);
    timers.current.add(timer);
  }, [entries, ready]);

  return (
    <div
      aria-live="polite"
      className="pointer-events-none fixed right-4 bottom-4 z-40 flex w-[min(22rem,calc(100vw-2rem))] flex-col gap-2 sm:right-6 sm:bottom-6"
    >
      {shown.map((entry) => {
        const allowed = entry.decision === "ALLOW";
        const held = entry.reason === "HumanConsentRequired";
        return (
          <div
            key={entry.seq}
            className={cx(
              "lit flex animate-toast items-center gap-3 rounded-2xl border bg-ink-850/95 p-3.5 backdrop-blur-xl",
              allowed
                ? "border-emerald-400/25"
                : held
                  ? "border-amber-400/40"
                  : "border-red-500/40",
            )}
          >
            <span
              className={cx(
                "grid size-9 shrink-0 place-items-center rounded-xl",
                allowed
                  ? "bg-emerald-400/10 text-emerald-300"
                  : held
                    ? "bg-amber-400/15 text-amber-300"
                    : "bg-red-600 text-white",
              )}
            >
              {allowed ? (
                <Check aria-hidden="true" className="size-4" />
              ) : held ? (
                <Hand aria-hidden="true" className="size-4" />
              ) : (
                <ShieldX aria-hidden="true" className="size-4" />
              )}
            </span>
            <span className="min-w-0">
              <span className="block font-semibold text-ink-50 text-sm">
                {allowed ? "Paid" : held ? "Held" : "Refused"}{" "}
                <span className="tabular-nums">{euros(entry.amount)}</span>
              </span>
              <span className="block truncate text-ink-300 text-xs">
                {allowed ? "Within the allowance" : reasonFor(entry.reason)}
              </span>
            </span>
            <span className="ml-auto font-mono text-[11px] text-ink-400">#{entry.seq}</span>
          </div>
        );
      })}
    </div>
  );
}
