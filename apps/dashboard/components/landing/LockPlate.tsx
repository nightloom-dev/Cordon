import { useId } from "react";
import { KEYS, THRESHOLD } from "./content";
import { cx, Screws } from "./parts";

/*
 * Fig. 1 of the landing: the lock account as a machine plate, drawn across the whole measure.
 * Four key cylinders stand in a row over one bolt, which runs along the plate into the keep in
 * the door frame. A key that turns draws the bolt back one throw, and it takes two throws to
 * leave the keep.
 *
 * The drawing keeps the proportions of the dashboard's figure, where a throw is 22 units, and
 * every length is given in those units. The page sets the throw in pixels as `--t`, so the plate
 * is the same drawing on a phone and on a desk. The spacing of the cylinders is the page's.
 */

const EASE = "cubic-bezier(0.3, 0.1, 0.2, 1)";

/** A length of the drawing: so many units, where 22 of them are one throw of the bolt. */
const u = (units: number) => `calc(var(--t) * ${(units / 22).toFixed(4)})`;

const CYLINDER = 116;
const STEM = 40;
const BOLT = 32;
const TIP = 40;
/** The plate under the bolt: the word for each key is stamped there. */
const FOOT = 50;
/** From the right edge of the drawing: the bottom of the keep's cavity, and the case's wall. */
const HOME = 13;
const CASE = 75;
const THROW = 22;

/** The graduations around a cylinder, from its centre: a long one at each quarter. */
const TICKS = Array.from({ length: 24 }, (_, at) => {
  const angle = ((at * 15 - 90) * Math.PI) / 180;
  const reach = at % 6 === 0 ? 58 : at % 2 === 0 ? 55 : 53;
  const point = (radius: number) =>
    `${(radius * Math.cos(angle)).toFixed(1)} ${(radius * Math.sin(angle)).toFixed(1)}`;
  return `M${point(50)}L${point(reach)}`;
}).join("");

function Cylinder({
  yours,
  turned,
  refusing,
  quick,
}: {
  yours: boolean;
  turned: boolean;
  refusing: boolean;
  quick: boolean;
}) {
  const hatch = useId();
  const stroke = yours ? "stroke-brass" : "stroke-ivory";
  const fill = yours ? "fill-brass" : "fill-ivory";
  return (
    <svg
      aria-hidden="true"
      viewBox="-60 -60 120 120"
      className="block"
      style={{ width: u(CYLINDER), height: u(CYLINDER) }}
    >
      <defs>
        <pattern
          id={hatch}
          width="9"
          height="9"
          patternUnits="userSpaceOnUse"
          patternTransform="rotate(45)"
        >
          <line x1="0" y1="0" x2="0" y2="9" strokeWidth="2.6" className="stroke-ivory" />
        </pattern>
      </defs>
      <circle
        r="58"
        fill="none"
        strokeWidth="1.5"
        vectorEffect="non-scaling-stroke"
        className="stroke-ivory"
      />
      <circle
        r="50"
        fill="none"
        strokeWidth="1"
        vectorEffect="non-scaling-stroke"
        className="stroke-dim"
      />
      <path
        d={TICKS}
        fill="none"
        strokeWidth="1"
        vectorEffect="non-scaling-stroke"
        className="stroke-dim"
      />
      {/* The plug: a quarter turn, and its key lies across. One that refuses is hatched. */}
      <g
        style={{
          transform: `rotate(${turned ? 90 : 0}deg)`,
          transition: `transform ${quick ? 180 : 420}ms ${EASE}`,
        }}
      >
        <circle
          r="34"
          fill={refusing ? `url(#${hatch})` : "none"}
          strokeWidth="1.5"
          vectorEffect="non-scaling-stroke"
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
          strokeWidth="1.3"
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
          className={cx(
            stroke,
            refusing ? "fill-ground" : "fill-none",
            "transition-opacity duration-200",
            turned ? "opacity-0" : "",
          )}
        />
      </g>
    </svg>
  );
}

/** The keep in the door frame, cut through: the bolt's tip sits in its cavity. */
function Keep() {
  const hatch = useId();
  return (
    <svg
      aria-hidden="true"
      viewBox="-1 -1 58 110"
      className="absolute right-0 block"
      style={{ width: u(58), height: u(110), bottom: `calc(${u(11)} + 1.5px)` }}
    >
      <defs>
        <pattern
          id={hatch}
          width="7"
          height="7"
          patternUnits="userSpaceOnUse"
          patternTransform="rotate(45)"
        >
          <line x1="0" y1="0" x2="0" y2="7" strokeWidth="1.1" className="stroke-dim" />
        </pattern>
      </defs>
      <path
        d="M0 6L14 0L28 10L42 0L56 6V102L42 108L28 98L14 108L0 102V76H44V32H0Z"
        fill={`url(#${hatch})`}
        strokeWidth="1.2"
        strokeLinejoin="round"
        vectorEffect="non-scaling-stroke"
        className="stroke-ivory"
      />
    </svg>
  );
}

/**
 * The lock as it stands after the keys in `turned` have turned. `refusing` are keys that were
 * asked and did not turn, `states` the word stamped under each key, and `quick` is for going
 * back to rest before the next request is drawn.
 */
export function LockPlate({
  turned,
  refusing,
  states,
  quick,
}: {
  turned: readonly number[];
  refusing: readonly number[];
  states: readonly string[];
  quick: boolean;
}) {
  const steps = Math.min(turned.length, THRESHOLD);
  const slide = quick ? `transform 180ms ${EASE}` : `transform 400ms ${EASE} 220ms`;
  const drawn = { transform: `translateX(calc(var(--t) * ${-steps}))`, transition: slide };
  const level = { bottom: `calc(${u(FOOT)} + 1.5px)`, height: u(BOLT) };
  const bolt =
    steps >= THRESHOLD
      ? "The bolt is withdrawn."
      : steps === 0
        ? "The bolt sits in its keep."
        : `The bolt has moved ${steps} of the ${THRESHOLD} steps it needs and still sits in its keep.`;
  return (
    <div className="[--t:11px] sm:[--t:16px] lg:[--t:19px] xl:[--t:22px]">
      <div className="relative isolate" style={{ paddingRight: u(CASE) }}>
        {/* The case, screwed to the door. */}
        <div className="relative rounded-[5px] border-[1.5px] border-ivory bg-panel px-1.5 pt-3.5 sm:px-5 sm:pt-6 xl:px-7 xl:pt-7">
          <Screws tone="dim" className="max-sm:hidden" />
          <ol className="grid grid-cols-4 items-end">
            {KEYS.map((key, at) => {
              const on = turned.includes(at);
              const no = refusing.includes(at);
              return (
                <li
                  key={key.id}
                  className="flex min-w-0 flex-col items-center lg:grid lg:grid-cols-[auto_minmax(0,1fr)] lg:items-start lg:gap-x-3.5 xl:gap-x-4"
                >
                  {/* Whose key it is: over its cylinder, and beside it where there is room. */}
                  <div className="mb-2 text-center sm:mb-3 lg:order-2 lg:mb-0 lg:flex lg:h-[calc(var(--t)*5.2727)] lg:flex-col lg:justify-center lg:text-left">
                    <div className="font-mono text-[11px] text-dim sm:text-[12px]">{key.id}</div>
                    <div
                      className={cx(
                        "caps mt-0.5 whitespace-nowrap text-[14px] leading-tight tracking-[0.03em] sm:text-[19px] sm:tracking-[0.05em] xl:text-[22px]",
                        key.yours ? "text-brass" : "text-ivory",
                      )}
                    >
                      {key.holder}
                    </div>
                    <div className="mt-0.5 text-[11.5px] text-steel leading-[1.3] sm:text-[13px]">
                      <span className="xl:hidden">{key.short}</span>
                      <span className="max-xl:hidden">{key.note}</span>
                    </div>
                  </div>
                  <div className="relative z-20 flex flex-col items-center">
                    <Cylinder yours={key.yours} turned={on} refusing={no} quick={quick} />
                    <span
                      aria-hidden="true"
                      className={cx(
                        "block border-x transition-colors duration-300",
                        on ? "border-ivory" : "border-dim",
                      )}
                      style={{ width: u(12), height: u(STEM) }}
                    />
                    {/* Where the cylinder bears on the bolt: filled once its key has turned. */}
                    <span
                      aria-hidden="true"
                      className="flex items-center justify-center"
                      style={{ height: u(BOLT) }}
                    >
                      <span
                        className={cx(
                          "block border transition-colors duration-300",
                          on ? "border-ivory bg-ivory" : "border-dim",
                        )}
                        style={{ width: u(16), height: u(16) }}
                      />
                    </span>
                    <span
                      className={cx(
                        "caps flex items-center whitespace-nowrap text-[10px] tracking-[0.05em] transition-colors duration-300 sm:text-[12px] sm:tracking-[0.1em]",
                        on || no ? "text-ivory" : "text-dim",
                      )}
                      style={{ height: u(FOOT) }}
                    >
                      {states[at]}
                    </span>
                  </div>
                </li>
              );
            })}
          </ol>
        </div>
        {/* The outline of where the bolt rests, then the bolt itself, through the case's wall. */}
        <div
          aria-hidden="true"
          className="absolute border border-dim border-dashed"
          style={{ ...level, right: u(HOME), width: u(THROW * THRESHOLD) }}
        />
        <div
          aria-hidden="true"
          className="absolute z-10 border-[1.5px] border-ivory bg-panel"
          style={{ ...level, ...drawn, left: u(57), right: u(HOME) }}
        >
          <div className="absolute inset-y-0 right-0 bg-ivory" style={{ width: u(TIP) }} />
        </div>
        <Keep />
      </div>
      {/* The count of keys turned, read off under the bolt's tip. */}
      <div aria-hidden="true" className="relative mt-1.5 h-7 max-sm:hidden">
        <span
          className="absolute top-[7px] border-steel border-t"
          style={{ right: u(HOME), width: u(THROW * THRESHOLD) }}
        />
        {[0, 1, 2].map((count) => (
          <span
            key={count}
            className="absolute top-0 flex translate-x-1/2 flex-col items-center"
            style={{ right: u(HOME + THROW * count) }}
          >
            <span className="h-[7px] border-steel border-l" />
            <span
              className={cx(
                "mt-1.5 font-mono text-[12px] leading-none",
                count === steps ? "font-bold text-ivory" : "text-steel",
              )}
            >
              {count}
            </span>
          </span>
        ))}
        <svg
          aria-hidden="true"
          width="9"
          height="8"
          viewBox="0 0 9 8"
          className="absolute -top-[3px] fill-ivory"
          style={{
            right: u(HOME),
            transform: `translateX(calc(50% - var(--t) * ${steps}))`,
            transition: slide,
          }}
        >
          <path d="M0 0h9L4.5 8z" />
        </svg>
        <span
          className="caps absolute top-[11px] whitespace-nowrap text-[12px] text-steel leading-none tracking-[0.1em]"
          style={{ right: u(HOME + THROW * THRESHOLD + 18) }}
        >
          Keys turned
        </span>
      </div>
      <p className="sr-only">{bolt}</p>
    </div>
  );
}
