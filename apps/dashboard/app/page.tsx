import { Concordium } from "@/components/landing/Concordium";
import { Developers } from "@/components/landing/Developers";
import { Difference } from "@/components/landing/Difference";
import { Footer } from "@/components/landing/Footer";
import { Header } from "@/components/landing/Header";
import { Hero } from "@/components/landing/Hero";
import { Keys } from "@/components/landing/Keys";
import { Limits } from "@/components/landing/Limits";
import { Production } from "@/components/landing/Production";
import { Refused } from "@/components/landing/Refused";
import { Testnet } from "@/components/landing/Testnet";

/*
 * The landing page. It is made of the repository's own facts and asks nothing of the Cordon
 * service: it reads the same whether the Guardian is up or not. The order is the order of a
 * reader's questions: what it is and whether it holds, how it differs, whose keys, what is
 * set, what was refused, what it is built on, how to run it, where it goes from here.
 */
export default function Home() {
  return (
    <>
      <Header />
      <main id="content">
        <Hero />
        <Difference />
        <Keys />
        <Limits />
        <Refused />
        <Concordium />
        <Developers />
        <Testnet />
        <Production />
      </main>
      <Footer />
    </>
  );
}
