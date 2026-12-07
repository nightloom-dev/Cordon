import { APPROACHES, type Stand } from "./content";
import { cx, Mark, Rich, Section } from "./parts";

const HEADS = [
  "Where the limit is enforced",
  "If the agent's key leaks",
  "If the agent is prompt-injected",
  "What it gives up",
] as const;

/*
 * On a desk the comparison is a table: one line of headings, a row for each approach. On a
 * phone a row is a block, and each of its cells carries its own heading. The headings are in
 * every row either way, so the table reads the same to someone who cannot see its columns.
 */
const ROW = "lg:grid lg:grid-cols-[minmax(0,0.82fr)_minmax(0,3fr)] lg:gap-x-9";
const CELLS = "lg:grid lg:grid-cols-3 lg:gap-x-9";
const HEAD = "caps text-[12px] text-steel tracking-[0.12em]";
const LABEL = "caps mb-1 block text-[11px] text-dim tracking-[0.12em] lg:sr-only";
const TEXT = "text-pretty text-[14.5px] text-steel leading-[1.5]";

function Cell({ label, stand }: { label: string; stand: Stand }) {
  return (
    <div className="max-lg:mt-5">
      <dt className={LABEL}>{label}</dt>
      <dd>
        <p className="caps flex gap-2.5 text-[18px] text-ivory leading-[1.15] tracking-[0.04em]">
          <Mark kind={stand.kind} />
          {stand.verdict}
        </p>
        <p className={cx(TEXT, "mt-1.5")}>
          <Rich>{stand.text}</Rich>
        </p>
      </dd>
    </div>
  );
}

/** The comparison: five places a spending limit can live, judged by what a stolen key does. */
export function Difference() {
  return (
    <Section
      id="difference"
      index="01"
      kicker="How it differs"
      title="Where the limit lives, and what a stolen key can do."
      lede="An agent that can pay holds a key, and a prompt injection, a bad plugin or a leak can put that key to work for someone else. What happens next depends on where the spending limit is enforced."
    >
      <div aria-hidden="true" className={cx(ROW, "pb-3 max-lg:hidden lg:px-6")}>
        <span className={HEAD}>{HEADS[0]}</span>
        <div className={CELLS}>
          {HEADS.slice(1).map((head) => (
            <span key={head} className={HEAD}>
              {head}
            </span>
          ))}
        </div>
      </div>
      <ul>
        {APPROACHES.map((each) => (
          <li
            key={each.where}
            className={cx(
              ROW,
              "py-7 lg:px-6",
              // The one this site is about is framed, as the lock's case is.
              each.cordon === true
                ? "mt-2 rounded-[3px] border-[1.5px] border-ivory bg-panel px-5"
                : "border-line border-t",
            )}
          >
            <div>
              <h3 className="caps text-[23px] text-ivory leading-[1.08] tracking-[0.03em]">
                {each.where}
              </h3>
              <p className={cx(TEXT, "mt-1.5")}>{each.how}</p>
            </div>
            <dl className={CELLS}>
              <Cell label={HEADS[1]} stand={each.leak} />
              <Cell label={HEADS[2]} stand={each.injected} />
              <div className="max-lg:mt-5">
                <dt className={LABEL}>{HEADS[3]}</dt>
                <dd className={TEXT}>
                  <Rich>{each.cost}</Rich>
                </dd>
              </div>
            </dl>
          </li>
        ))}
      </ul>
      <p className="caps mt-6 flex flex-wrap gap-x-7 gap-y-2 text-[12px] text-steel tracking-[0.12em]">
        <span className="flex gap-2.5">
          <Mark kind="holds" />
          The limit holds
        </span>
        <span className="flex gap-2.5">
          <Mark kind="partly" />
          Holds on a condition
        </span>
        <span className="flex gap-2.5">
          <Mark kind="moves" />
          The money moves
        </span>
      </p>
    </Section>
  );
}
