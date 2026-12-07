import { ALWAYS, MAY, NEVER, PLATE, TERMS } from "./content";
import { cx, Screws, Section, Sub } from "./parts";

const LINE = "flex gap-3 text-[15.5px] text-ivory leading-snug";

/** What the principal sets: the demo's mandate as its rating plate, then the same in sentences. */
export function Limits() {
  return (
    <Section
      id="limits"
      index="03"
      kicker="The mandate"
      title="You set the limits once, in euros."
      lede="Give an agent a budget in a euro stablecoin and it buys on its own within the limits below, coming to you only above the amount you chose. The dashboard sets the mandate out as a machine's rating plate, and these are the demo's figures. Fees are sponsored, so the account holds the stablecoin and 0 CCD."
    >
      {/* Brass: the plate is the principal's, as their two keys are. */}
      <div className="relative rounded-[3px] border border-brass px-5 pt-9 pb-7 sm:px-9">
        <Screws tone="brass" />
        <p className="caps text-[12px] text-steel tracking-[0.14em]">
          Mandate Nº 1 · Orchestrator · the demo's figures
        </p>
        <dl className="mt-4 grid grid-cols-2 gap-y-6 lg:grid-cols-4">
          {PLATE.map((each, at) => (
            <div
              key={each.label}
              className={cx(
                "min-w-0 pr-3",
                at % 2 === 0 ? "" : "border-rule border-l pl-4 sm:pl-7",
                at === 2 ? "lg:border-rule lg:border-l lg:pl-7" : "",
              )}
            >
              <dt className="caps text-[12px] text-steel tracking-[0.12em]">{each.label}</dt>
              <dd>
                <span className="block font-cond font-semibold text-[clamp(38px,5.2vw,64px)] text-ivory tabular-nums leading-[1.05]">
                  {each.value}
                </span>
                <span className="mt-0.5 block text-[13px] text-steel leading-[1.4]">
                  {each.note}
                </span>
              </dd>
            </div>
          ))}
        </dl>
        <dl className="mt-7 grid gap-x-7 sm:grid-cols-2 lg:grid-cols-4">
          {TERMS.map((each) => (
            <div key={each.label} className="border-rule border-t py-3">
              <dt className="caps text-[12px] text-steel tracking-[0.12em]">{each.label}</dt>
              <dd className="caps mt-0.5 text-[18px] text-ivory leading-[1.2] tracking-[0.03em]">
                {each.value}
              </dd>
            </div>
          ))}
        </dl>
      </div>

      <div className="mt-10 grid gap-x-12 gap-y-9 md:grid-cols-3">
        <div>
          <Sub>Your agent may</Sub>
          <ul className="mt-3.5 space-y-3">
            {MAY.map((each) => (
              <li key={each} className={LINE}>
                <span aria-hidden="true" className="mt-[0.42em] size-[7px] shrink-0 bg-ivory" />
                {each}
              </li>
            ))}
          </ul>
        </div>
        <div>
          <Sub>It can never</Sub>
          <ul className="mt-3.5 space-y-3">
            {NEVER.map((each) => (
              <li key={each} className={LINE}>
                {/* Hatched, as what is guarded is everywhere on the page. */}
                <span
                  aria-hidden="true"
                  className="hatch mt-[0.28em] size-[11px] shrink-0 border border-ivory text-ivory"
                />
                {each}
              </li>
            ))}
          </ul>
        </div>
        <div>
          <Sub>You can always</Sub>
          <ul className="mt-3.5 space-y-3">
            {ALWAYS.map((each) => (
              <li key={each} className={LINE}>
                <span aria-hidden="true" className="mt-[0.42em] size-[7px] shrink-0 bg-brass" />
                {each}
              </li>
            ))}
          </ul>
        </div>
      </div>
    </Section>
  );
}
