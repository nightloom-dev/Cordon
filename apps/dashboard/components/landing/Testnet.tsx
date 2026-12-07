import { known, SITE } from "@/lib/site";
import { TESTNET } from "./content";
import { FOCUS, Rich, Section } from "./parts";

/**
 * The run on Concordium testnet, one explorer page for each part of it. A row is shown once
 * its link is in `lib/site.ts`, and the whole section is left out while there is none.
 */
export function Testnet() {
  const rows = TESTNET.flatMap(([id, what]) => {
    const link = SITE.testnet[id];
    return known(link) ? [{ id, what, link }] : [];
  });
  if (rows.length === 0) {
    return null;
  }
  return (
    <Section
      id="testnet"
      index="07"
      kicker="Proof on testnet"
      title="The same run on Concordium testnet."
      lede="Each line opens a page of a Concordium testnet explorer, where the account, its keys and the transactions of the run can be read."
    >
      <ul className="border-line border-b">
        {rows.map((row) => (
          <li key={row.id} className="border-line border-t">
            <a
              href={row.link}
              target="_blank"
              rel="noreferrer"
              className={`group flex min-h-13 items-center justify-between gap-6 py-3.5 text-[16px] text-ivory leading-[1.4] hover:text-brass ${FOCUS}`}
            >
              <span>
                <Rich>{row.what}</Rich>
              </span>
              <span className="caps shrink-0 text-[13px] text-steel tracking-[0.1em] group-hover:text-brass">
                Open in the explorer
              </span>
            </a>
          </li>
        ))}
      </ul>
    </Section>
  );
}
