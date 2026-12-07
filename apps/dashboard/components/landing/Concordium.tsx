import { source } from "@/lib/site";
import { PARTS, PAYMENT } from "./content";
import { Rich, Section, Sub, TextLink } from "./parts";

/** One payment from end to end, then each part of Concordium it runs on and where it is used. */
export function Concordium() {
  return (
    <Section
      id="concordium"
      index="05"
      kicker="Built on Concordium"
      title="What each part of Concordium does here."
      lede="Cordon is made of the protocol's own parts: identity, the Agent Registry and agent payments. Each one below does a job in every purchase, and each links to the file where it is used."
    >
      <Sub>One payment, in five steps</Sub>
      <ol className="mt-4 grid gap-y-6 lg:grid-cols-5 lg:gap-x-0">
        {PAYMENT.map((each, at) => (
          <li
            key={each.what}
            className="relative border-ivory max-lg:border-l max-lg:pl-6 lg:border-t lg:pt-5 lg:pr-7"
          >
            {/* The step's mark on the line: the fourth is where the second key turns or holds. */}
            <span
              aria-hidden="true"
              className={
                at === 3
                  ? "absolute size-[11px] border border-ivory bg-ivory max-lg:top-1 max-lg:-left-[6px] lg:-top-[6px] lg:left-0"
                  : "absolute size-[11px] border border-ivory bg-ground max-lg:top-1 max-lg:-left-[6px] lg:-top-[6px] lg:left-0"
              }
            />
            <p className="font-mono text-[12px] text-dim">
              <span className="sr-only">Step </span>
              {at + 1}
            </p>
            <p className="caps mt-1 text-[17px] text-ivory leading-[1.15] tracking-[0.04em]">
              {each.who}
            </p>
            <p className="mt-1.5 text-pretty text-[14.5px] text-steel leading-[1.5]">
              <Rich>{each.what}</Rich>
            </p>
          </li>
        ))}
      </ol>

      <div className="mt-14">
        {PARTS.map((group) => (
          <div
            key={group.group}
            className="grid gap-x-12 gap-y-3 border-line border-t py-8 lg:grid-cols-[minmax(0,0.22fr)_minmax(0,1fr)]"
          >
            <h3 className="caps text-[clamp(24px,2.4vw,30px)] text-ivory leading-none tracking-[0.02em]">
              {group.group}
            </h3>
            <dl>
              {group.parts.map((part, at) => (
                <div
                  key={part.name}
                  className={
                    at === 0
                      ? "grid gap-x-9 gap-y-1.5 pb-5 md:grid-cols-[minmax(0,0.42fr)_minmax(0,1fr)]"
                      : "grid gap-x-9 gap-y-1.5 border-line border-t py-5 md:grid-cols-[minmax(0,0.42fr)_minmax(0,1fr)]"
                  }
                >
                  <dt className="font-semibold text-[16.5px] text-ivory leading-[1.35]">
                    {part.name}
                  </dt>
                  <dd className="min-w-0">
                    <p className="text-pretty text-[15.5px] text-steel leading-[1.55]">
                      <Rich>{part.does}</Rich>
                    </p>
                    <p className="mt-0.5 font-mono text-[12px]">
                      <TextLink href={source(part.file)} className="inline-block break-all py-1.5">
                        {part.at}
                      </TextLink>
                    </p>
                  </dd>
                </div>
              ))}
            </dl>
          </div>
        ))}
      </div>
    </Section>
  );
}
