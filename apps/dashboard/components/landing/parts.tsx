import Link from "next/link";
import { createElement, Fragment, type ReactNode } from "react";

/*
 * The pieces the landing's sections share. They are the landing's own, so that the page keeps
 * standing while the dashboard's components are reworked: a section and its heading, a link
 * drawn as a button, the four keys as dots, a plate with its screws, a block of code.
 */

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

export const FOCUS =
  "focus-visible:outline-2 focus-visible:outline-brass focus-visible:outline-offset-2";

/** A part of the page: a line across the measure, what it is about, a heading, the rest. */
export function Section({
  id,
  index,
  kicker,
  title,
  lede,
  children,
}: {
  id: string;
  index: string;
  kicker: string;
  title: string;
  lede?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section
      id={id}
      aria-labelledby={`${id}-title`}
      className="scroll-mt-[58px] border-line border-t"
    >
      <div className="wrap py-[clamp(56px,7.5vw,104px)]">
        <p className="caps flex items-baseline gap-3 text-[13px] text-steel tracking-[0.14em]">
          <span className="font-mono font-normal text-[12px] text-dim tracking-normal">
            {index}
          </span>
          {kicker}
        </p>
        <h2
          id={`${id}-title`}
          className="caps mt-3 max-w-[980px] text-balance text-[clamp(32px,4.1vw,56px)] text-ivory leading-[0.98] tracking-[0.005em]"
        >
          {title}
        </h2>
        {lede === undefined ? null : (
          <p className="mt-5 max-w-[700px] text-pretty text-[17px] text-steel leading-[1.55]">
            {lede}
          </p>
        )}
        <div className="mt-[clamp(28px,3.4vw,44px)]">{children}</div>
      </div>
    </section>
  );
}

/** A smaller heading inside a section. */
export function Sub({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <h3 className={cx("caps text-[13px] text-steel tracking-[0.12em]", className)}>{children}</h3>
  );
}

const TONES = {
  // The principal's own move: opening their dashboard.
  brass:
    "caps border border-brass bg-brass text-ground tracking-[0.07em] hover:border-ivory hover:bg-ivory",
  line: "caps border border-ivory text-ivory tracking-[0.07em] hover:bg-ivory hover:text-ground",
};

const SIZES = {
  sm: "min-h-11 px-3.5 text-[14px]",
  lg: "min-h-13 px-7 text-[17px]",
};

/**
 * A link drawn as the dashboard draws a button. One inside the site goes without a reload, and
 * nothing is fetched before it is pressed: the landing asks the network for nothing.
 */
export function ButtonLink({
  href,
  tone = "brass",
  size = "lg",
  className,
  children,
}: {
  href: string;
  tone?: keyof typeof TONES;
  size?: keyof typeof SIZES;
  className?: string;
  children: ReactNode;
}) {
  const look = cx(
    "inline-flex shrink-0 select-none items-center justify-center gap-2.5 whitespace-nowrap rounded-xs transition-colors duration-150",
    FOCUS,
    SIZES[size],
    TONES[tone],
    className,
  );
  return href.startsWith("/") ? (
    <Link href={href} prefetch={false} className={look}>
      {children}
    </Link>
  ) : (
    <a href={href} target="_blank" rel="noreferrer" className={look}>
      {children}
    </a>
  );
}

/** A link in a line of text: to a file of the repository, to another site. */
export function TextLink({
  href,
  className,
  children,
}: {
  href: string;
  className?: string;
  children: ReactNode;
}) {
  const outside = !href.startsWith("/") && !href.startsWith("#");
  return (
    <a
      href={href}
      {...(outside ? { target: "_blank", rel: "noreferrer" } : {})}
      className={cx(
        "text-ivory underline decoration-rule underline-offset-[3px] hover:text-brass hover:decoration-brass",
        FOCUS,
        className,
      )}
    >
      {children}
    </a>
  );
}

/** A code, a command, a name from the source: set in the counter's face. */
export function Mono({ children }: { children: ReactNode }) {
  return <code className="font-mono text-[0.86em] text-ivory">{children}</code>;
}

/**
 * A sentence from `content.ts`, where a name from the source is written between backticks:
 * those parts are set as code, the rest as it stands.
 */
export function Rich({ children }: { children: string }) {
  const parts = children
    .split("`")
    .map((part, at) => (at % 2 === 1 ? createElement(Mono, null, part) : part));
  return createElement(Fragment, null, ...parts);
}

/**
 * The account's four keys at their smallest: the ones named are filled in. The first two are
 * the principal's and are drawn in brass, as what is the principal's is across the page.
 */
export function KeyDots({
  turned,
  label,
  large = false,
}: {
  turned: readonly number[];
  label: string;
  large?: boolean;
}) {
  return (
    <svg
      role="img"
      aria-label={label}
      width={large ? 93 : 62}
      height={large ? 21 : 14}
      viewBox="0 0 62 14"
      className="block shrink-0"
    >
      {[0, 1, 2, 3].map((at) => (
        <circle
          key={at}
          cx={7 + at * 16}
          cy="7"
          r="5"
          strokeWidth="1.4"
          className={cx(
            turned.includes(at) ? (at < 2 ? "fill-brass" : "fill-ivory") : "fill-none",
            at < 2 ? "stroke-brass" : "stroke-ivory",
          )}
        />
      ))}
    </svg>
  );
}

export type Holding = "holds" | "partly" | "moves";

/** How a limit stands up, as a drawing marks it: solid, hatched, or an empty dashed outline. */
export function Mark({ kind }: { kind: Holding }) {
  return (
    <span
      aria-hidden="true"
      className={cx(
        "mt-[0.2em] size-[11px] shrink-0 border border-ivory",
        kind === "holds" ? "bg-ivory" : kind === "partly" ? "hatch text-ivory" : "border-dashed",
      )}
    />
  );
}

const CORNERS = [
  ["top-2 left-2", 25],
  ["top-2 right-2", -40],
  ["bottom-2 left-2", 60],
  ["right-2 bottom-2", 10],
] as const;

/** A screw in each corner of whatever is fixed to the door: a plate, the lock's case. */
export function Screws({ tone, className }: { tone: "brass" | "dim"; className?: string }) {
  return CORNERS.map(([corner, turn]) => (
    <svg
      key={corner}
      aria-hidden="true"
      width="14"
      height="14"
      viewBox="-7 -7 14 14"
      className={cx("pointer-events-none absolute", corner, className)}
    >
      <g
        transform={`rotate(${turn})`}
        fill="none"
        strokeWidth="1.1"
        className={tone === "brass" ? "stroke-brass" : "stroke-dim"}
      >
        <circle r="6" />
        <line x1="-4" x2="4" />
      </g>
    </svg>
  ));
}

/** A file, a command or an answer, as it is typed. It scrolls in its own frame while the page stays put. */
export function Code({ label, children }: { label: string; children: string }) {
  return (
    <figure className="min-w-0 rounded-[3px] border border-line bg-panel">
      <figcaption className="caps border-line border-b px-4 py-2.5 text-[12px] text-steel tracking-[0.12em] sm:px-5">
        {label}
      </figcaption>
      <pre
        // biome-ignore lint/a11y/noNoninteractiveTabindex: a frame that scrolls has to take the keyboard.
        tabIndex={0}
        className="overflow-x-auto px-4 py-4 font-mono text-[12.5px] text-ivory leading-[1.75] focus-visible:outline-2 focus-visible:outline-brass focus-visible:-outline-offset-2 sm:px-5"
      >
        <code>{children}</code>
      </pre>
    </figure>
  );
}
