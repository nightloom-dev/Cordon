/** How the dashboard words dates, amounts of time and what an agent may buy. */
import { SCOPE } from "@cordon/sdk/browser";

export const CATEGORIES = [
  { bit: SCOPE.data, label: "Data and APIs", note: "Datasets, paid API calls" },
  { bit: SCOPE.regulatedGoods, label: "Age-restricted goods", note: "Sold only to adults" },
  { bit: SCOPE.compute, label: "Compute", note: "GPU and server time" },
] as const;

/** The categories a scope mask permits, as people call them. */
export function scopeLabels(mask: number): string[] {
  return CATEGORIES.filter(({ bit }) => (mask & bit) !== 0).map(({ label }) => label);
}

const DAY = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short" });
const DAY_OF_YEAR = new Intl.DateTimeFormat("en-GB", {
  day: "numeric",
  month: "short",
  year: "numeric",
});
const CLOCK = new Intl.DateTimeFormat("en-GB", {
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

/** "12 Dec", or "12 Dec 2026" with the year. */
export function day(when: string | number | Date, year = false): string {
  const date = new Date(when);
  return Number.isNaN(date.getTime()) ? "" : (year ? DAY_OF_YEAR : DAY).format(date);
}

/** A time of day, from an instant given in seconds or in milliseconds. */
export function clock(when: number | string): string {
  const date = new Date(typeof when === "number" && when < 1e12 ? when * 1000 : when);
  return Number.isNaN(date.getTime()) ? "" : CLOCK.format(date);
}

/** "MM/YY", as a card says when it ends. */
export function validThru(when: string | number | Date): string {
  const date = new Date(when);
  return `${String(date.getMonth() + 1).padStart(2, "0")}/${String(date.getFullYear()).slice(2)}`;
}

export function plural(count: number, one: string, many = `${one}s`): string {
  return `${count} ${count === 1 ? one : many}`;
}
