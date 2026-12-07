import { SITE, source } from "@/lib/site";
import { CHECKS, COMMANDS, MCP_CONFIG, TOOLS, TREE } from "./content";
import { Code, Section, Sub, TextLink } from "./parts";

const ROW = "border-line border-t py-3";

/** How an agent is connected, how the demo is run, and what its 21 lines say. */
export function Developers() {
  return (
    <Section
      id="developers"
      index="06"
      kicker="For developers"
      title="Connect an agent: an MCP server with six tools."
      lede="The agent side is an MCP server over stdio. Add it to Claude Code, Cursor or a LangGraph agent with the configuration below, and the agent pays under a mandate with one tool call."
    >
      <Code label="MCP configuration, as the README gives it">{MCP_CONFIG}</Code>

      <Sub className="mt-10">The six tools</Sub>
      <dl className="mt-3 grid gap-x-10 md:grid-cols-2 lg:grid-cols-3">
        {TOOLS.map((each) => (
          <div key={each.name} className={ROW}>
            <dt className="font-mono text-[13px] text-ivory">{each.name}</dt>
            <dd className="mt-1 text-pretty text-[14.5px] text-steel leading-[1.5]">{each.does}</dd>
          </div>
        ))}
      </dl>

      <div className="mt-12 grid gap-x-12 gap-y-10 lg:grid-cols-2">
        <div>
          <Sub>Run it</Sub>
          <dl className="mt-3">
            {COMMANDS.map((each) => (
              <div key={each.run} className={ROW}>
                <dt className="break-words font-mono text-[13px] text-ivory">
                  <span aria-hidden="true" className="select-none text-dim">
                    ${" "}
                  </span>
                  {each.run}
                </dt>
                <dd className="mt-1 text-[14.5px] text-steel leading-[1.5]">{each.does}</dd>
              </div>
            ))}
          </dl>
        </div>
        <div>
          <Sub>In the repository</Sub>
          <dl className="mt-3">
            {TREE.map(([path, what]) => (
              <div key={path} className={ROW}>
                <dt className="font-mono text-[13px] text-ivory">{path}</dt>
                <dd className="mt-1 text-[14.5px] text-steel leading-[1.5]">{what}</dd>
              </div>
            ))}
          </dl>
          <p className="mt-4 text-[14.5px] text-steel leading-[1.5]">
            The wire formats and a test vector are in{" "}
            <TextLink href={source("docs/WIRE.md")}>docs/WIRE.md</TextLink>, and everything else in{" "}
            <TextLink href={SITE.github}>the repository</TextLink>.
          </p>
        </div>
      </div>

      <details className="group mt-12 rounded-[3px] border border-line bg-panel">
        <summary className="caps flex min-h-13 cursor-pointer select-none list-none items-center gap-3.5 px-4 text-[15px] text-ivory tracking-[0.08em] focus-visible:outline-2 focus-visible:outline-brass focus-visible:-outline-offset-2 sm:px-5 [&::-webkit-details-marker]:hidden">
          <span
            aria-hidden="true"
            className="w-3 font-mono font-normal text-[15px] text-steel tracking-normal group-open:hidden"
          >
            +
          </span>
          <span
            aria-hidden="true"
            className="hidden w-3 font-mono font-normal text-[15px] text-steel tracking-normal group-open:inline"
          >
            −
          </span>
          The 21 checks, as the script prints them
        </summary>
        <div className="border-line border-t px-4 py-4 sm:px-5">
          <ol className="space-y-1.5 font-mono text-[12.5px] text-ivory leading-[1.6]">
            {CHECKS.map((each, at) => (
              <li key={each} className="grid grid-cols-[2.2em_3.6em_minmax(0,1fr)]">
                <span className="text-dim">{at + 1}</span>
                <span className="text-steel">PASS</span>
                <span className="min-w-0 break-words">{each}</span>
              </li>
            ))}
          </ol>
          <p className="mt-4 text-[13px] text-steel leading-[1.5]">
            The script also prints a transaction hash after each payment and the root the proof was
            checked under. They are left out here because they differ from run to run.
          </p>
        </div>
      </details>
    </Section>
  );
}
