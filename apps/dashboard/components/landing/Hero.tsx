import { known, SITE } from "@/lib/site";
import { ButtonLink } from "./parts";
import { Simulator } from "./Simulator";

/*
 * The first screen, read from top to bottom across the whole measure: what Cordon is, the
 * claim, the lock that makes the claim true, four requests to try on it, and where to go next.
 */
export function Hero() {
  return (
    <section aria-labelledby="hero-title" className="wrap pt-[clamp(26px,3.6vw,48px)]">
      {/* The headline is sized by the measure, so that it spans it on one line where it can. */}
      <div className="@container">
        <p className="caps text-[13px] text-ivory tracking-[0.14em] sm:text-[16px]">
          Spending limits for AI agents on Concordium
        </p>
        <h1
          id="hero-title"
          className="mt-3 font-cond font-semibold text-[min(15cqw,104px)] text-ivory uppercase leading-[0.9] tracking-[-0.005em] lg:mt-4 lg:whitespace-nowrap lg:text-[7.72cqw]"
        >
          Publish the key. <br className="lg:hidden" />
          The money stays.
        </h1>
      </div>

      <Simulator />

      <div className="mt-[clamp(36px,4.4vw,56px)] pb-[clamp(52px,6.5vw,92px)]">
        <p className="max-w-[820px] text-pretty text-[19px] text-ivory leading-[1.45] sm:text-[22px]">
          The money stays on an ordinary Concordium account in your custody: four keys, two needed
          to sign. Your agent holds one, and Cordon's co-signer adds the second only to a payment
          your mandate allows.
        </p>
        <div className="mt-7 flex flex-wrap items-center gap-3">
          <ButtonLink href="/dashboard">Open the dashboard</ButtonLink>
          {known(SITE.video) ? (
            <ButtonLink href={SITE.video} tone="line">
              Watch the demo
            </ButtonLink>
          ) : null}
          <ButtonLink href={SITE.github} tone="line">
            Source on GitHub
          </ButtonLink>
        </div>
        <p className="mt-4 max-w-[640px] text-[14px] text-steel leading-[1.5]">
          The dashboard shows the agent's private key as a QR code and lets you try to steal with
          it.
        </p>
      </div>
    </section>
  );
}
