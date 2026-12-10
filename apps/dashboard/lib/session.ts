/**
 * The visitor's demo session, kept in this browser: the mandate the Guardian opened for them
 * and the token that speaks for it. Whoever holds the token is that mandate's principal, so
 * it stays in local storage and goes nowhere but back to the Guardian.
 */
"use client";

import type { DemoSession } from "@cordon/sdk/browser";
import { useSyncExternalStore } from "react";

const KEY = "cordon:demo-session";
const listeners = new Set<() => void>();
// The same object for the same stored text: a snapshot must not change between renders.
let last: { readonly raw: string | null; readonly session: DemoSession | null } | null = null;

/** The session as it is stored now. In the browser only. */
export function currentSession(): DemoSession | null {
  const raw = window.localStorage.getItem(KEY);
  if (last === null || last.raw !== raw) {
    let session: DemoSession | null = null;
    try {
      const parsed = raw === null ? null : (JSON.parse(raw) as Partial<DemoSession>);
      if (typeof parsed?.mandateId === "number" && typeof parsed.token === "string") {
        session = parsed as DemoSession;
      }
    } catch {
      // Not a session: as if there were none.
    }
    last = { raw, session };
  }
  return last.session;
}

/** Takes up a session, or with `null` leaves the one there is. */
export function setSession(session: DemoSession | null): void {
  if (session === null) {
    window.localStorage.removeItem(KEY);
  } else {
    window.localStorage.setItem(KEY, JSON.stringify(session));
  }
  for (const listener of listeners) {
    listener();
  }
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  // Another tab of this browser took one up, or left it.
  window.addEventListener("storage", listener);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", listener);
  };
}

export function useSession(): DemoSession | null {
  return useSyncExternalStore(subscribe, currentSession, () => null);
}
