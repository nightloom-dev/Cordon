import { SIGNERS } from "./content";
import { KeyDots, Mono, Section } from "./parts";

/** Which keys sign, and what the pair can do: the whole of the account's rule in four lines. */
export function Keys() {
  return (
    <Section
      id="keys"
      index="02"
      kicker="The lock account"
      title="Any two of four keys sign. Two are yours."
      lede="The lock account is an ordinary Concordium account: one credential, four keys, a threshold of two. It is yours: the money is never deposited into a contract or handed to Cordon. What can happen to it depends on which keys sign."
    >
      <ul className="border-line border-b">
        {SIGNERS.map((each) => (
          <li
            key={each.name}
            className="grid grid-cols-[auto_minmax(0,1fr)] items-baseline gap-x-5 gap-y-2 border-line border-t py-6 md:grid-cols-[auto_minmax(0,0.95fr)_minmax(0,1.7fr)] md:gap-x-10"
          >
            <span className="self-center">
              <KeyDots turned={each.keys} label={`Keys that sign: ${each.name}`} large />
            </span>
            <p className="min-w-0">
              <span className="block font-mono text-[13px] text-ivory">{each.name}</span>
              <span className="mt-0.5 block text-[14.5px] text-steel leading-[1.4]">
                {each.who}
              </span>
            </p>
            <p className="min-w-0 max-md:col-span-2">
              <span className="caps block text-[clamp(24px,2.5vw,32px)] text-ivory leading-[1.05] tracking-[0.03em]">
                {each.can}
              </span>
              <span className="mt-1 block text-pretty text-[16px] text-steel leading-[1.5]">
                {each.why}
              </span>
            </p>
          </li>
        ))}
      </ul>
      <div className="mt-8 grid gap-x-14 gap-y-5 md:grid-cols-2">
        <p className="text-pretty text-[16px] text-steel leading-[1.55]">
          <Mono>k0</Mono> is also the wallet you manage the mandate with. It sets the limits,
          approves a purchase above the amount you chose and presses the kill switch.
        </p>
        <p className="text-pretty text-[16px] text-steel leading-[1.55]">
          You never depend on the operator. If Cordon's co-signer is down or compromised,{" "}
          <Mono>k0 + k1</Mono> still withdraw the whole balance, and the co-signer's key alone moves
          nothing.
        </p>
      </div>
    </Section>
  );
}
