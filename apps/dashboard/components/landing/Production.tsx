import { ON_TESTNET, source } from "@/lib/site";
import { CUSTODY, MILESTONES, ROADMAP, STATUS } from "./content";
import { cx, Rich, Section, Sub, TextLink } from "./parts";

const THREE = "md:grid md:grid-cols-[minmax(0,0.6fr)_minmax(0,2fr)] md:gap-x-9";
const TWO = "md:grid md:grid-cols-2 md:gap-x-9";
const HEAD = "caps block text-[12px] text-dim tracking-[0.12em]";

/**
 * A table of three columns. On a phone a row is a block and each cell stands under its own
 * heading; the headings are in every row either way, for whoever cannot see the columns.
 */
function Table({
  label,
  heads,
  rows,
}: {
  label: string;
  heads: readonly [string, string, string];
  rows: readonly (readonly [string, string, string])[];
}) {
  const [, ...others] = heads;
  return (
    <div className="mt-3 border-line border-b">
      <div aria-hidden="true" className={cx(THREE, "pb-2.5 max-md:hidden")}>
        <span className={HEAD}>{heads[0]}</span>
        <div className={TWO}>
          {others.map((head) => (
            <span key={head} className={HEAD}>
              {head}
            </span>
          ))}
        </div>
      </div>
      <ul aria-label={label}>
        {rows.map(([first, ...cells]) => (
          <li key={first} className={cx(THREE, "border-line border-t py-4")}>
            <p className="font-semibold text-[16px] text-ivory leading-[1.4]">{first}</p>
            <dl className={TWO}>
              {cells.map((cell, at) => (
                <div key={cell} className="max-md:mt-2.5">
                  <dt className={cx(HEAD, "mb-0.5 text-[11px] md:sr-only")}>{others[at]}</dt>
                  <dd className="text-pretty text-[15.5px] text-steel leading-[1.5]">
                    <Rich>{cell}</Rich>
                  </dd>
                </div>
              ))}
            </dl>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** What this build is, what a production Cordon is, and how one becomes the other. */
export function Production() {
  return (
    <Section
      id="production"
      index={ON_TESTNET ? "08" : "07"}
      kicker="Path to production"
      title="From this build to mainnet."
      lede="The hackathon build runs the whole flow. Production changes who keeps each key and replaces Cordon's own parts with Concordium's as they ship, while agents and merchants change nothing."
    >
      <Sub>Where the build stands</Sub>
      <ul className="mt-3 border-line border-b">
        {STATUS.map((each) => (
          <li
            key={each.part}
            className="grid gap-x-9 gap-y-1 border-line border-t py-4 md:grid-cols-[minmax(0,0.75fr)_minmax(0,1fr)]"
          >
            <span className="font-semibold text-[16px] text-ivory leading-[1.4]">{each.part}</span>
            <span className="text-[15.5px] text-steel leading-[1.5]">
              <Rich>{ON_TESTNET && each.linked !== undefined ? each.linked : each.state}</Rich>
            </span>
          </li>
        ))}
      </ul>

      <Sub className="mt-12">Who holds the keys</Sub>
      <Table
        label="Who holds each key, in this build and in production"
        heads={["Key", "In this build", "In production"]}
        rows={CUSTODY.map((each) => [each.key, each.now, each.later])}
      />
      <p className="mt-4 max-w-[760px] text-pretty text-[15.5px] text-steel leading-[1.55]">
        Two things hold in both columns. No single key moves money: the agent's key alone is refused
        by the network, and the Guardian's alone as well. And your own two keys withdraw the whole
        balance if the Guardian is down or compromised.
      </p>

      <Sub className="mt-12">Following Concordium's roadmap</Sub>
      <Table
        label="Concordium features that replace parts of Cordon"
        heads={["Concordium feature", "What Cordon uses today", "What changes when it ships"]}
        rows={ROADMAP.map((each) => [each.feature, each.today, each.later])}
      />

      <Sub className="mt-12">Milestones</Sub>
      <ol className="mt-5 grid gap-y-7 md:grid-cols-2 lg:grid-cols-4">
        {MILESTONES.map((each) => (
          <li
            key={each.id}
            className="relative border-ivory max-md:border-l max-md:pl-6 md:border-t md:pt-5 md:pr-8"
          >
            <span
              aria-hidden="true"
              className="absolute size-[11px] border border-ivory bg-ground max-md:top-1 max-md:-left-[6px] md:-top-[6px] md:left-0"
            />
            <p className="font-mono text-[12px] text-dim">{each.id}</p>
            <p className="caps mt-1 text-[22px] text-ivory leading-[1.1] tracking-[0.03em]">
              {each.when}
            </p>
            <p className="mt-1.5 text-pretty text-[14.5px] text-steel leading-[1.5]">
              <Rich>{each.scope}</Rich>
            </p>
          </li>
        ))}
      </ol>
      <p className="mt-5 text-[13px] text-steel leading-[1.5]">
        Dates of Concordium's features are taken from its public roadmap as read in December 2026.
        They are Concordium's to keep.
      </p>

      <div className="mt-12 grid gap-x-14 gap-y-8 md:grid-cols-2">
        <div>
          <Sub>Who stands behind it</Sub>
          <p className="mt-3 text-pretty text-[16px] text-steel leading-[1.55]">
            The operator is a European legal entity with a Concordium company identity and an LEI.
            It runs the Guardian and the facilitator and answers for them. Cordon stores no personal
            data. It is shown proofs of statements, such as over 18 and resident in the EU, and the
            documents behind them stay with the identity provider.
          </p>
        </div>
        <div>
          <Sub>How it earns</Sub>
          <p className="mt-3 text-pretty text-[16px] text-steel leading-[1.55]">
            A fee of 0.3 to 0.5 percent on sponsored stablecoin payments, below card acquiring and
            without chargebacks, and a subscription for corporate fleets: mandates, sub-mandates and
            the audit vault. The audit log exports as evidence for record-keeping under the EU AI
            Act, Article 12.
          </p>
        </div>
      </div>
      <p className="mt-8 text-[15.5px] text-steel">
        The full plan is in{" "}
        <TextLink href={source("docs/PATH_TO_PRODUCTION.md")}>docs/PATH_TO_PRODUCTION.md</TextLink>.
      </p>
    </Section>
  );
}
