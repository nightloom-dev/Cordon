import Link from "next/link";
import { Logo } from "@/components/ui";
import { SITE, source } from "@/lib/site";
import { FOCUS, TextLink } from "./parts";

const LINK = `inline-flex min-h-11 items-center text-ivory underline decoration-rule underline-offset-[3px] hover:text-brass hover:decoration-brass ${FOCUS}`;

/** The dashboard's footer, with what the build was made for and the ways out of the page. */
export function Footer() {
  return (
    <footer className="border-line border-t">
      <div className="wrap pt-[18px] pb-9 text-[13px] text-steel">
        <div className="flex flex-wrap items-center gap-x-7 gap-y-2">
          <span className="caps flex items-center gap-[9px] font-bold text-[15px] text-ivory tracking-[0.14em]">
            <span aria-hidden="true">
              <Logo size={16} />
            </span>
            Cordon
          </span>
          <span>One account, four keys, two to sign</span>
          <span>Fees are sponsored: the account holds no CCD</span>
          <nav aria-label="Elsewhere" className="flex flex-wrap gap-x-6 sm:ml-auto">
            <Link href="/dashboard" prefetch={false} className={LINK}>
              Open the dashboard
            </Link>
            <a href={SITE.github} target="_blank" rel="noreferrer" className={LINK}>
              Source on GitHub
            </a>
            <a
              href={source("docs/DEMO_SCRIPT.md")}
              target="_blank"
              rel="noreferrer"
              className={LINK}
            >
              Demo script
            </a>
          </nav>
        </div>
        <p className="mt-3 max-w-[760px] leading-[1.5]">
          Built for the{" "}
          <TextLink href={SITE.hackathon}>Concordium Trusted Agents Hackathon</TextLink> (Encode
          Club, December 2026). EUDemo, the demo's stablecoin, stands in for a regulated euro PLT.
        </p>
      </div>
    </footer>
  );
}
