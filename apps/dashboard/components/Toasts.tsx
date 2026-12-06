"use client";

import type { AuditEntry } from "@cordon/sdk/browser";
import { useEffect, useRef, useState } from "react";
import { euros } from "@/lib/cordon";
import { read } from "@/lib/decisions";
import { Dots } from "./lock";
import { cx, Seq } from "./ui";

const SHOWN_FOR = 5200;

/**
 * Decisions as they are made: each new entry of the log is shown for a few seconds, so a
 * purchase or an attack made elsewhere is seen here at once. Clicks pass through it. It
 * stands at the left: the right of a screen is where its verdicts and its buttons are.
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
      className="pointer-events-none fixed bottom-4 left-4 z-40 flex w-[min(22rem,calc(100vw-2rem))] flex-col gap-2 sm:bottom-6 sm:left-6"
    >
      {shown.map((entry) => {
        // A hold that has only just been made is still the principal's to answer.
        const reading = read(entry, true);
        const allowed = reading.outcome === "paid";
        const asked = reading.outcome === "asked";
        return (
          <div
            key={entry.seq}
            className={cx(
              "animate-toast rounded-xs border bg-panel px-4 py-3.5",
              allowed ? "border-rule" : asked ? "border-brass" : "border-ivory",
            )}
          >
            <div className="flex items-center justify-between gap-4">
              <span
                className={cx(
                  "font-cond font-semibold text-[26px] uppercase leading-none",
                  allowed ? "text-steel" : asked ? "text-brass" : "text-ivory",
                )}
              >
                {allowed ? "Paid" : asked ? "Held" : "Bolt held"} ·{" "}
                <span className="tabular-nums">{euros(entry.amount)}</span>
              </span>
              <Dots turned={reading.turned} waiting={reading.waiting} />
            </div>
            <div className="mt-1.5 flex items-baseline justify-between gap-4 text-[14px] text-steel">
              <span className="min-w-0 truncate">
                {allowed ? "Within the allowance" : reading.detail}
              </span>
              <span className="caps shrink-0 text-[13px] text-dim tracking-[0.06em]">
                <Seq value={entry.seq} />
              </span>
            </div>
          </div>
        );
      })}
    </div>
  );
}
