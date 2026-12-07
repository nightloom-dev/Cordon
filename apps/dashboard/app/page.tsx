import { redirect } from "next/navigation";

/* Until the landing page is in, the root goes straight to the dashboard. */
export default function Home() {
  redirect("/dashboard");
}
