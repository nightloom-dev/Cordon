import { Logo } from "@/components/ui";
import { ButtonLink, cx, FOCUS } from "./parts";

/** The parts of the page a reader may want to go straight to. */
const NAV = [
  ["#difference", "Compare"],
  ["#keys", "Keys"],
  ["#limits", "Limits"],
  ["#refused", "Refusals"],
  ["#concordium", "Concordium"],
  ["#developers", "Developers"],
  ["#production", "Production"],
] as const;

/** The header the dashboard has, with the page's parts where the dashboard has its tabs. */
export function Header() {
  return (
    <header className="sticky top-0 z-30 border-line border-b bg-ground">
      <a
        href="#content"
        className={cx(
          "caps sr-only z-40 bg-ivory px-4 py-2 text-[14px] text-ground tracking-[0.08em] focus:not-sr-only focus:absolute focus:top-2 focus:left-2",
          FOCUS,
        )}
      >
        Skip to the content
      </a>
      <div className="wrap flex items-center gap-x-4 sm:gap-x-9">
        <a
          href="/"
          className="flex shrink-0 items-center gap-3 py-3.5 focus-visible:outline-2 focus-visible:outline-brass focus-visible:outline-offset-4"
        >
          <span aria-hidden="true">
            <Logo />
          </span>
          <span className="caps font-bold text-[23px] text-ivory leading-none tracking-[0.14em]">
            Cordon
          </span>
        </a>
        <nav
          aria-label="On this page"
          className="flex items-stretch gap-x-5 self-stretch max-lg:hidden xl:gap-x-7"
        >
          {NAV.map(([href, name]) => (
            <a
              key={href}
              href={href}
              className="caps flex items-center text-[14px] text-steel tracking-[0.1em] transition-colors hover:text-ivory focus-visible:outline-2 focus-visible:outline-brass focus-visible:-outline-offset-2 xl:text-[15px]"
            >
              {name}
            </a>
          ))}
        </nav>
        <ButtonLink href="/dashboard" size="sm" className="ml-auto">
          Open the dashboard
        </ButtonLink>
      </div>
    </header>
  );
}
