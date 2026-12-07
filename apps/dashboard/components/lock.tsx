"use client";

import { type ReactNode, useEffect, useId, useState, useSyncExternalStore } from "react";
import { cx } from "./ui";

/*
 * The lock, and the things drawn from it. The account opens to any two of four keys, so every
 * answer the page gives is shown as that: which keys turned, and where it left the bolt.
 */

/** The account's four keys, in the order of their indices. */
export const KEYS = [
  { id: "k0", holder: "You", note: "Your wallet", key: "your wallet key", yours: true },
  {
    id: "k1",
    holder: "You",
    note: "Recovery, kept offline",
    key: "your recovery key",
    yours: true,
  },
  {
    id: "k2",
    holder: "The agent",
    note: "Published on this page",
    key: "the agent's key",
    yours: false,
  },
  {
    id: "k3",
    holder: "Co-signer",
    note: "Turns for purchases only",
    key: "the co-signer's key",
    yours: false,
  },
] as const;

/** How many of the four have to turn for the bolt to leave its keep. */
export const THRESHOLD = 2;

const named = (keys: readonly number[]) => keys.flatMap((at) => KEYS[at]?.key ?? []).join(" and ");

function said(turned: readonly number[], waiting: readonly number[]): string {
  const first = turned.length === 0 ? "No key turned" : `Turned: ${named(turned)}`;
  return waiting.length === 0 ? first : `${first}. Waiting for you: ${named(waiting)}`;
}

/** The lock at its smallest, beside a decision: four keys, the ones that turned filled in. */
export function Dots({
  turned,
  waiting = [],
}: {
  turned: readonly number[];
  waiting?: readonly number[];
}) {
  return (
    <svg
      role="img"
      aria-label={said(turned, waiting)}
      width="62"
      height="14"
      viewBox="0 0 62 14"
      className="block shrink-0"
    >
      {KEYS.map((key, at) => {
        const wait = waiting.includes(at);
        return (
          <circle
            key={key.id}
            cx={7 + at * 16}
            cy="7"
            r="5"
            strokeWidth="1.4"
            {...(wait ? { strokeDasharray: "2.4 2.2" } : {})}
            className={cx(
              turned.includes(at) ? (key.yours ? "fill-brass" : "fill-ivory") : "fill-none",
              key.yours || wait ? "stroke-brass" : "stroke-ivory",
            )}
          />
        );
      })}
    </svg>
  );
}

// --- Fig. 1: four cylinders over one bolt ---------------------------------------------------

/** Where the first cylinder stands, how far apart they are, and the height they sit at. */
const FIRST = 95.5;
const APART = 179;
const CY = 104;
/** The bolt's tip at rest, deep in the keep, and how far one key draws it back. */
const HOME = 784;
const THROW = 22;
const EASE = "cubic-bezier(0.3, 0.1, 0.2, 1)";

/** The graduations around a cylinder, from its centre: a long one at each quarter. */
const TICKS = Array.from({ length: 24 }, (_, at) => {
  const angle = ((at * 15 - 90) * Math.PI) / 180;
  const reach = at % 6 === 0 ? 58 : at % 2 === 0 ? 55 : 53;
  const point = (radius: number) =>
    `${(radius * Math.cos(angle)).toFixed(1)} ${(radius * Math.sin(angle)).toFixed(1)}`;
  return `M${point(50)}L${point(reach)}`;
}).join("");

const SCREWS = [
  [26, 26, 20],
  [702, 26, -35],
  [26, 274, 70],
  [702, 274, 5],
] as const;

function Cylinder({
  x,
  yours,
  turned,
  waiting,
  quick,
}: {
  x: number;
  yours: boolean;
  turned: boolean;
  waiting: boolean;
  quick: boolean;
}) {
  const brass = yours || waiting;
  const stroke = brass ? "stroke-brass" : "stroke-ivory";
  const fill = brass ? "fill-brass" : "fill-ivory";
  return (
    <g transform={`translate(${x} ${CY})`}>
      <circle r="58" fill="none" strokeWidth="1.5" className="stroke-ivory" />
      <circle r="50" fill="none" strokeWidth="1" className="stroke-dim" />
      <path d={TICKS} fill="none" strokeWidth="1" className="stroke-dim" />
      {/* The plug: a quarter turn, and its key lies across. */}
      <g
        style={{
          transform: `rotate(${turned ? 90 : 0}deg)`,
          transition: `transform ${quick ? 180 : 420}ms ${EASE}`,
        }}
      >
        <circle
          r="34"
          fill="none"
          strokeWidth="1.5"
          {...(waiting ? { strokeDasharray: "5 4.2" } : {})}
          className={stroke}
        />
        <path d="M0 -45L-5 -36L5 -36Z" className={fill} />
        <rect
          x="-5"
          y="-27"
          width="10"
          height="54"
          rx="2"
          className={cx(fill, "transition-opacity duration-200", turned ? "" : "opacity-0")}
        />
        <path
          d="M-4.5 -20h9v13h5v8h-5v19h-9z"
          fill="none"
          strokeWidth="1.3"
          strokeLinejoin="round"
          className={cx(stroke, "transition-opacity duration-200", turned ? "opacity-0" : "")}
        />
      </g>
      <path
        d={`M-6 58V${212 - CY}M6 58V${212 - CY}`}
        fill="none"
        strokeWidth={turned ? 1.5 : 1}
        className={cx("transition-colors duration-300", turned ? "stroke-ivory" : "stroke-dim")}
      />
    </g>
  );
}

/**
 * The lock as a drawing: four key cylinders over one bolt. Each key that turns draws the bolt
 * back one step, and it takes two steps to leave the keep. `quick` is for going back to rest.
 */
export function LockFigure({
  turned,
  waiting = [],
  quick = false,
}: {
  turned: readonly number[];
  waiting?: readonly number[];
  quick?: boolean;
}) {
  const hatch = useId();
  const steps = Math.min(turned.length, THRESHOLD);
  const slide = {
    transform: `translateX(${-THROW * steps}px)`,
    transition: quick ? `transform 180ms ${EASE}` : `transform 400ms ${EASE} 220ms`,
  };
  const bolt =
    steps >= THRESHOLD
      ? "The bolt is withdrawn."
      : steps === 0
        ? "The bolt sits in its keep."
        : `The bolt has moved ${steps} of the ${THRESHOLD} steps it needs and still sits in its keep.`;
  return (
    <svg
      viewBox="0 0 800 326"
      width="100%"
      role="img"
      aria-label={`The lock: four key cylinders over one bolt. ${said(turned, waiting)}. ${bolt}`}
      className="block h-auto"
    >
      <defs>
        <pattern
          id={hatch}
          width="7"
          height="7"
          patternUnits="userSpaceOnUse"
          patternTransform="rotate(45)"
        >
          <line x1="0" y1="0" x2="0" y2="7" strokeWidth="1" className="stroke-dim" />
        </pattern>
      </defs>
      {/* The case, screwed to the door. */}
      <rect
        x="6"
        y="6"
        width="716"
        height="288"
        rx="5"
        fill="none"
        strokeWidth="1.5"
        className="stroke-ivory"
      />
      {SCREWS.map(([x, y, turn]) => (
        <g
          key={`${x}-${y}`}
          transform={`translate(${x} ${y}) rotate(${turn})`}
          fill="none"
          strokeWidth="1.1"
          className="stroke-dim"
        >
          <circle r="6" />
          <line x1="-4" x2="4" />
        </g>
      ))}
      {/* The keep in the frame, cut through, and the outline of where the bolt rests. */}
      <path
        d="M740 180L754 174L768 184L782 174L796 180V276L782 282L768 272L754 282L740 276V250H784V206H740Z"
        fill={`url(#${hatch})`}
        strokeWidth="1.2"
        strokeLinejoin="round"
        className="stroke-ivory"
      />
      <rect
        x={HOME - THROW * THRESHOLD}
        y="212"
        width={THROW * THRESHOLD}
        height="32"
        fill="none"
        strokeWidth="1"
        strokeDasharray="3 3"
        className="stroke-dim"
      />
      {KEYS.map((key, at) => (
        <Cylinder
          key={key.id}
          x={FIRST + at * APART}
          yours={key.yours}
          turned={turned.includes(at)}
          waiting={waiting.includes(at)}
          quick={quick}
        />
      ))}
      <g style={slide}>
        <rect
          x={HOME - 722}
          y="212"
          width="722"
          height="32"
          strokeWidth="1.5"
          className="fill-panel stroke-ivory"
        />
        <rect x={HOME - 40} y="212" width="40" height="32" className="fill-ivory" />
      </g>
      {/* Where each cylinder bears on the bolt: filled once its key has turned. */}
      {KEYS.map((key, at) => (
        <rect
          key={key.id}
          x={FIRST + at * APART - 8}
          y="220"
          width="16"
          height="16"
          strokeWidth="1"
          className={cx(
            "transition-colors duration-300",
            turned.includes(at) ? "fill-ivory stroke-ivory" : "fill-none stroke-dim",
          )}
        />
      ))}
      {/* The count of keys turned, read off under the bolt's tip. */}
      <path
        d={`M${HOME - THROW * 2} 302H${HOME}M${HOME - THROW * 2} 296V302M${HOME - THROW} 296V302M${HOME} 296V302`}
        fill="none"
        strokeWidth="1"
        className="stroke-steel"
      />
      <path d={`M${HOME} 300l-4.5 -9h9z`} className="fill-ivory" style={slide} />
      <g fontSize="12" textAnchor="middle" className="font-mono">
        {[2, 1, 0].map((count) => (
          <text
            key={count}
            x={HOME - THROW * count}
            y="320"
            className={count === steps ? "fill-ivory font-bold" : "fill-steel"}
          >
            {count}
          </text>
        ))}
      </g>
      <text
        x="726"
        y="320"
        fontSize="13"
        letterSpacing="1"
        textAnchor="end"
        className="fill-steel font-cond font-semibold"
      >
        KEYS TURNED
      </text>
    </svg>
  );
}

/** Whose each key is, set under its cylinder, and whether it has turned. */
export function LockLegend({
  turned,
  waiting = [],
}: {
  turned: readonly number[];
  waiting?: readonly number[];
}) {
  return (
    // The case takes this much of the drawing's width: the keep stands to the right of it.
    <div className="mt-3.5 ml-[0.75%] grid w-[89.5%] grid-cols-4">
      {KEYS.map((key, at) => {
        const wait = waiting.includes(at);
        const on = turned.includes(at);
        return (
          // On a phone a column is as wide as its longest word, so nothing in it is padded.
          <div key={key.id} className="min-w-0 text-center sm:px-1.5">
            <div className="font-mono text-[12px] text-dim">{key.id}</div>
            <div
              className={cx(
                "caps mt-1 whitespace-nowrap text-[14px] leading-tight tracking-[0.03em] sm:text-[19px] sm:tracking-[0.05em]",
                key.yours ? "text-brass" : "text-ivory",
              )}
            >
              {key.holder}
            </div>
            <div className="mt-0.5 text-[12px] text-steel leading-[1.35] sm:text-[13px]">
              {key.note}
            </div>
            <div
              className={cx(
                "caps mt-2 whitespace-nowrap text-[11px] tracking-[0.06em] transition-colors duration-300 sm:text-[12px] sm:tracking-[0.1em]",
                wait ? "text-brass" : on ? "text-ivory" : "text-dim",
              )}
            >
              {wait ? "Waits for you" : on ? "Turned" : "Not turned"}
            </div>
          </div>
        );
      })}
    </div>
  );
}

const CALM = "(prefers-reduced-motion: reduce)";

function useCalm(): boolean {
  return useSyncExternalStore(
    (notify) => {
      const query = window.matchMedia(CALM);
      query.addEventListener("change", notify);
      return () => query.removeEventListener("change", notify);
    },
    () => window.matchMedia(CALM).matches,
    () => false,
  );
}

/** Milliseconds: the lock shown at rest, then each key with the step of the bolt it gives. */
const REST = 340;
const STAGE = 680;

/**
 * A new request is drawn as it went: the lock at rest, then each key that turned, one after
 * another, the bolt a step with each. The request the page opened on is shown as it ended,
 * and so is every one for whoever asks for less motion.
 */
export function useTurning(
  seq: number | null,
  turned: readonly number[],
): { shown: readonly number[]; resting: boolean; settled: boolean } {
  const calm = useCalm();
  const [seen, setSeen] = useState(seq);
  // How many of the keys have been drawn turning; `null` when nothing is being played.
  const [step, setStep] = useState<number | null>(null);
  if (seen !== seq) {
    setSeen(seq);
    setStep(seq === null || calm ? null : 0);
  }
  const keys = turned.length;
  useEffect(() => {
    if (step === null) {
      return;
    }
    const timer = setTimeout(
      () => setStep(step < keys ? step + 1 : null),
      step === 0 ? REST : STAGE,
    );
    return () => clearTimeout(timer);
  }, [step, keys]);
  return {
    shown: step === null ? turned : turned.slice(0, step),
    resting: step === 0,
    settled: step === null,
  };
}

// --- the counter, the rule and the plate ----------------------------------------------------

const DIGITS = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"] as const;
/** The height of one digit on its wheel, in pixels. */
const WHEEL = 44;

/** A counter of the kind a machine carries: one wheel a digit, rolling to the next. */
export function Odometer({ value, places = 6 }: { value: number; places?: number }) {
  const digits = String(Math.max(0, Math.trunc(value)))
    .padStart(places, "0")
    .slice(-places);
  // The zeros before the number are there, and dimmer: the last wheel always counts.
  const first = Math.max(0, digits.search(/[1-9]|.$/));
  // A wheel is its place from the right: the units stay the units.
  const wheels = [...digits].map((digit, at) => ({
    digit: Number(digit),
    place: places - at,
    leading: at < first,
  }));
  return (
    <span aria-hidden="true" className="inline-flex gap-[3px]">
      {wheels.map((wheel) => (
        <span
          key={wheel.place}
          style={{ height: WHEEL }}
          className={cx(
            "box-content w-[30px] overflow-hidden rounded-xs border border-rule bg-panel text-center font-bold font-mono text-[27px]",
            wheel.leading ? "text-dim" : "text-ivory",
          )}
        >
          <span
            className="block transition-transform duration-700 ease-[cubic-bezier(0.3,0.1,0.2,1)]"
            style={{ transform: `translateY(${-wheel.digit * WHEEL}px)` }}
          >
            {DIGITS.map((each) => (
              <span
                key={each}
                className="block"
                style={{ height: WHEEL, lineHeight: `${WHEEL}px` }}
              >
                {each}
              </span>
            ))}
          </span>
        </span>
      ))}
    </span>
  );
}

/** The marks under a rule: every twentieth, a longer one at each tenth and at each half. */
const RULE = Array.from({ length: 21 }, (_, at) => {
  const x = Math.min(99.9, Math.max(0.1, at * 5));
  return `M${x} 0V${at % 10 === 0 ? 8 : at % 2 === 0 ? 5 : 3}`;
}).join("");

/**
 * A budget as a rule: ivory for what is spent, hatching for what was handed down to another
 * agent, and the cap marked in brass at its end. Both are in hundredths of the cap.
 */
export function Gauge({
  spent,
  delegated,
  label,
}: {
  spent: number;
  delegated: number;
  label: string;
}) {
  const first = Math.min(100, Math.max(0, spent));
  const second = Math.min(100 - first, Math.max(0, delegated));
  return (
    <div role="img" aria-label={label}>
      <div className="flex h-3 border-brass border-r-2 bg-panel">
        <div className="bg-ivory transition-[width] duration-700" style={{ width: `${first}%` }} />
        <div
          className="hatch text-ivory transition-[width] duration-700"
          style={{ width: `${second}%` }}
        />
      </div>
      <svg
        aria-hidden="true"
        width="100%"
        height="8"
        viewBox="0 0 100 8"
        preserveAspectRatio="none"
        className="block"
      >
        <path
          d={RULE}
          fill="none"
          strokeWidth="1"
          vectorEffect="non-scaling-stroke"
          className="stroke-dim"
        />
      </svg>
    </div>
  );
}

const CORNERS = [
  ["top-2 left-2", 25],
  ["top-2 right-2", -40],
  ["bottom-2 left-2", 60],
  ["right-2 bottom-2", 10],
] as const;

/** A rating plate, as a machine carries one: a brass edge and a screw in each corner. */
export function Plate({ className, children }: { className?: string; children: ReactNode }) {
  return (
    <div className={cx("relative rounded-[3px] border border-brass", className)}>
      {CORNERS.map(([corner, turn]) => (
        <svg
          key={corner}
          aria-hidden="true"
          width="14"
          height="14"
          viewBox="-7 -7 14 14"
          className={cx("absolute", corner)}
        >
          <g transform={`rotate(${turn})`} fill="none" strokeWidth="1.1" className="stroke-brass">
            <circle r="6" />
            <line x1="-4" x2="4" />
          </g>
        </svg>
      ))}
      {children}
    </div>
  );
}

/** One figure on a plate: what it is, the figure, and a line under it. */
export function PlateField({
  label,
  value,
  note,
  tone = "plain",
  onClick,
}: {
  label: string;
  value: ReactNode;
  note?: ReactNode;
  tone?: "plain" | "yours" | "strong";
  onClick?: () => void;
}) {
  const body = (
    <>
      <span className="caps block text-[12px] text-steel tracking-[0.12em]">{label}</span>
      <span className="mt-0.5 block font-cond font-semibold text-[30px] text-ivory tabular-nums leading-[1.1]">
        {value}
      </span>
      {note === undefined ? null : (
        <span
          className={cx(
            "block text-[13px]",
            tone === "yours" ? "text-brass" : tone === "strong" ? "text-ivory" : "text-steel",
          )}
        >
          {note}
        </span>
      )}
    </>
  );
  const frame = "min-w-0 border-rule border-l px-[22px] py-1.5 text-left";
  return onClick === undefined ? (
    <div className={frame}>{body}</div>
  ) : (
    <button
      type="button"
      onClick={onClick}
      className={cx(
        frame,
        "transition-colors hover:bg-panel focus-visible:outline-2 focus-visible:outline-brass focus-visible:-outline-offset-2",
      )}
    >
      {body}
    </button>
  );
}

/** The part of a figure said smaller, after it: "of €50.00". */
export function Lesser({ children }: { children: ReactNode }) {
  // It moves to the next line whole, when it moves: "of €50.00" is never cut after "of".
  return (
    <>
      {" "}
      <span className="whitespace-nowrap text-[18px] text-steel">{children}</span>
    </>
  );
}
