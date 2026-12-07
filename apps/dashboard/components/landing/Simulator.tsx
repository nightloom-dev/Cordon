"use client";

import { useEffect, useId, useState } from "react";
import { KEYS, SCENARIOS, type Scenario } from "./content";
import { LockPlate } from "./LockPlate";
import { cx, FOCUS } from "./parts";

/*
 * The hero: the lock, and four requests to put to it. Each is drawn as it goes in the demo:
 * the lock at rest, then every key that is asked, one after another, the bolt a throw with each
 * that turns. The page opens on the first one as it ended, a stolen key and the bolt held, and
 * whoever asks for less motion gets every answer at once.
 */

/** Milliseconds: the lock shown at rest, then each key that is asked. */
const REST = 300;
const STAGE = 680;

const CALM = "(prefers-reduced-motion: reduce)";

const LOOKS = {
  // What a thief would press: dashed until it is tried.
  attack: {
    off: "border-ivory border-dashed text-ivory hover:border-solid hover:bg-ivory hover:text-ground",
    on: "border-ivory bg-ivory text-ground",
  },
  plain: {
    off: "border-ivory text-ivory hover:bg-ivory hover:text-ground",
    on: "border-ivory bg-ivory text-ground",
  },
  // The principal's own move, in brass as their keys are.
  yours: {
    off: "border-brass text-brass hover:bg-brass hover:text-ground",
    on: "border-brass bg-brass text-ground",
  },
};

export function Simulator() {
  const [scenario, setScenario] = useState<Scenario>(SCENARIOS[0]);
  // How many of the keys asked have been drawn; `null` once the request has ended.
  const [step, setStep] = useState<number | null>(null);
  const name = useId();
  const asked = scenario.asked.length;

  useEffect(() => {
    if (step === null) {
      return;
    }
    const timer = setTimeout(
      () => setStep(step < asked ? step + 1 : null),
      step === 0 ? REST : STAGE,
    );
    return () => clearTimeout(timer);
  }, [step, asked]);

  const play = (next: Scenario) => {
    setScenario(next);
    setStep(window.matchMedia(CALM).matches ? null : 0);
  };

  const settled = step === null;
  const drawn = settled ? scenario.asked : scenario.asked.slice(0, step);
  const turned = drawn.filter((each) => each.turns).map((each) => each.key);
  const refusing = drawn.filter((each) => !each.turns).map((each) => each.key);
  const states = KEYS.map((key, at) =>
    settled
      ? (scenario.states[at] ?? key.id)
      : turned.includes(at)
        ? "Turned"
        : refusing.includes(at)
          ? "Refuses"
          : "Not turned",
  );
  // The answer goes out at once when a request starts and comes in as the bolt settles.
  const fade = settled ? "transition-opacity duration-200" : "opacity-0";

  return (
    <div>
      <figure className="mt-[clamp(20px,2.6vw,32px)]">
        <figcaption className="caps mb-2.5 flex flex-wrap justify-between gap-x-8 gap-y-0.5 text-[12px] text-steel tracking-[0.12em]">
          <span>Fig. 1 · The lock account: four keys, any two sign</span>
          <span>It holds €50.00 and 0 CCD</span>
        </figcaption>
        <LockPlate turned={turned} refusing={refusing} states={states} quick={step === 0} />
      </figure>

      <p className="mt-5 flex flex-wrap items-baseline gap-x-3.5 gap-y-0.5 sm:mt-3">
        <span id={name} className="caps text-[14px] text-ivory tracking-[0.12em]">
          Try the lock
        </span>
        <span className="text-[14px] text-steel">Press a request and watch which keys turn.</span>
      </p>
      {/* biome-ignore lint/a11y/useSemanticElements: a fieldset would bring its own frame and legend. */}
      <div
        role="group"
        aria-labelledby={name}
        className="mt-3 grid grid-cols-2 gap-2 sm:gap-3 lg:grid-cols-4"
      >
        {SCENARIOS.map((each) => {
          const on = each.id === scenario.id;
          return (
            <button
              key={each.id}
              type="button"
              aria-pressed={on}
              onClick={() => play(each)}
              className={cx(
                "caps min-h-14 select-none text-balance rounded-xs border px-3 py-2 text-[14px] leading-[1.12] tracking-[0.06em] transition-colors duration-150 sm:text-[15px] xl:text-[16px]",
                FOCUS,
                LOOKS[each.tone][on ? "on" : "off"],
              )}
            >
              {each.label}
            </button>
          );
        })}
      </div>

      {/* The four answers lie in one cell, the tallest setting its height, so the page below
          keeps its place whichever request is pressed. Only the one asked for is shown or read. */}
      <div className="mt-7 grid">
        {SCENARIOS.map((each) => {
          const on = each.id === scenario.id;
          const shown = on ? fade : "";
          return (
            <div
              key={each.id}
              aria-hidden={!on}
              className={cx(
                "col-start-1 row-start-1 grid content-start gap-x-12 gap-y-4 lg:grid-cols-[300px_minmax(0,1fr)] lg:items-start xl:grid-cols-[340px_minmax(0,1fr)]",
                on ? "" : "invisible",
              )}
            >
              <p
                className={cx(
                  "font-cond font-semibold text-[clamp(42px,4.6vw,62px)] uppercase leading-[0.9]",
                  shown,
                )}
              >
                <span className="block text-ivory">{each.verdict[0]}</span>
                <span className="block text-dim">{each.verdict[1]}</span>
              </p>
              <div className="max-w-[720px] lg:pt-1">
                <p className="text-pretty text-[16px] text-ivory leading-[1.5] sm:text-[17px]">
                  {each.tried}
                </p>
                <div className={shown}>
                  <p className="mt-1.5 text-pretty text-[16px] text-steel leading-[1.5] sm:text-[17px]">
                    {each.answer}
                  </p>
                  <p className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 text-[13px] text-steel">
                    <code className="rounded-xs border border-rule px-2 py-1 font-mono text-[12.5px] text-ivory">
                      {each.code}
                    </code>
                    {each.basis}
                  </p>
                </div>
              </div>
            </div>
          );
        })}
      </div>

      {/* The answer in one piece, said once the bolt has come to rest. */}
      <p role="status" className="sr-only">
        {settled
          ? `${scenario.label}. ${scenario.verdict.join(" ")} ${scenario.answer} ${scenario.code}.`
          : ""}
      </p>
    </div>
  );
}
