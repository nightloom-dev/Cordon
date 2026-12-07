import { ON_TESTNET, source } from "@/lib/site";
import { REFUSERS } from "./content";
import { Mono, Section, TextLink } from "./parts";

const FIGURES = [
  { value: "21 of 21", label: "checks pass", note: "one script, pnpm e2e" },
  { value: "13", label: "requests refused", note: "each with the code of whoever refused it" },
  { value: "€34.00", label: "paid in four purchases", note: "out of a budget of €50.00" },
] as const;

/** Every request the demo refuses, set out by who refuses it: the network, the co-signer, the contract. */
export function Refused() {
  return (
    <Section
      id="refused"
      index="04"
      kicker="What the demo refuses"
      title="Thirteen requests the demo refuses, and who refuses each."
      lede="The end-to-end script buys, attacks, asks for consent, kills a branch and checks the audit log. Thirteen of its 21 checks are requests that must fail, and each fails at one of three places."
    >
      <dl className="grid gap-y-5 border-line border-y py-6 sm:grid-cols-3">
        {FIGURES.map((each, at) => (
          <div
            key={each.label}
            className={at === 0 ? "" : "sm:border-rule sm:border-l sm:pl-[clamp(20px,3vw,40px)]"}
          >
            <dt className="caps text-[12px] text-steel tracking-[0.12em]">{each.label}</dt>
            <dd>
              <span className="block font-cond font-semibold text-[clamp(40px,5vw,60px)] text-ivory tabular-nums leading-[1.05]">
                {each.value}
              </span>
              <span className="block text-[13px] text-steel">{each.note}</span>
            </dd>
          </div>
        ))}
      </dl>

      {REFUSERS.map((group) => (
        <div
          key={group.id}
          className="grid gap-x-12 gap-y-5 border-line border-b py-9 lg:grid-cols-[minmax(0,0.36fr)_minmax(0,1fr)]"
        >
          <div>
            <h3 className="caps text-[clamp(26px,2.7vw,34px)] text-ivory leading-none tracking-[0.02em]">
              {group.who}
            </h3>
            <p className="caps mt-2 text-[12px] text-steel tracking-[0.12em]">
              Refuses {group.refusals.length} of the 13
            </p>
            <p className="mt-3 max-w-[420px] text-pretty text-[14.5px] text-steel leading-[1.5]">
              {group.how}
            </p>
          </div>
          <ol>
            {group.refusals.map((each, at) => (
              <li
                key={each.check}
                className={
                  at === 0
                    ? "grid gap-x-6 gap-y-1.5 pb-4 sm:grid-cols-[52px_minmax(0,1fr)_auto] sm:items-baseline"
                    : "grid gap-x-6 gap-y-1.5 border-line border-t py-4 sm:grid-cols-[52px_minmax(0,1fr)_auto] sm:items-baseline"
                }
              >
                <span className="font-mono text-[12px] text-dim">
                  <span className="sr-only">Check </span>Nº {each.check}
                </span>
                <p className="min-w-0 text-pretty text-[16px] text-ivory leading-[1.45]">
                  {each.tried}
                  {each.note === undefined ? null : (
                    <span className="block text-[14.5px] text-steel">{each.note}</span>
                  )}
                </p>
                <code className="break-all font-mono text-[12.5px] text-ivory sm:text-right">
                  {each.code}
                </code>
              </li>
            ))}
          </ol>
        </div>
      ))}

      <div className="mt-8 grid gap-x-14 gap-y-5 md:grid-cols-2">
        <p className="text-pretty text-[16px] text-steel leading-[1.55]">
          The other eight checks are what has to work: the four purchases, the sub-mandate, the
          balance of €50.00 and 0 CCD, an inclusion proof of a blocked attack that verifies while a
          forged entry's does not, and the export of the mandate as a Protocol 11 lock.
        </p>
        <p className="text-pretty text-[16px] text-steel leading-[1.55]">
          {ON_TESTNET
            ? "The same run is on Concordium testnet, linked further down this page. "
            : "All 21 pass against the mock backend and against the Rust Guardian, facilitator and contracts on a simulated chain. The run on Concordium testnet comes next, and its links go on this page once they exist. "}
          Reproduce it with <Mono>pnpm e2e --mock</Mono>, or read{" "}
          <TextLink href={source("scripts/e2e-demo.ts")}>the script</TextLink>.
        </p>
      </div>
    </Section>
  );
}
