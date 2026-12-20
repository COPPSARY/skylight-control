import type { Metadata } from "next";
import Link from "next/link";
import { PageHead } from "@/components/page-head";
import { Closing } from "@/components/closing";
import { repo } from "@/lib/site";

export const metadata: Metadata = { title: "FAQ" };

const groups: { title: string; items: [string, React.ReactNode][] }[] = [
  {
    title: "Getting started",
    items: [
      ["Is it free?", "Yes. Armourless is free and open source under GPL-3.0. You can read the code, build it yourself and change it."],
      ["Windows says “Windows protected your PC”. Is it safe?", <>That warning appears for new apps that aren't code-signed yet. Choose More info → Run anyway. To be sure the file is the real one, compare its fingerprint with the one on the <Link href="/download" className="link">download page</Link>.</>],
      ["Does it start with Windows?", "Only if you turn on Start with Windows, in details or the tray menu. It then starts hidden in the tray and puts your settings back."],
      ["Which laptops does it support?", <>It was built and tested on an ROG Zephyrus M16 (GU604VI). See <Link href="/compatibility" className="link">compatibility</Link> for what has been checked.</>],
    ],
  },
  {
    title: "Using it",
    items: [
      ["Do I need to remove the vendor's own software?", "No. Armourless works alongside it and follows it on keys you both use, so a press never counts twice."],
      ["Why does the panel take a moment to open sometimes?", "After it has been hidden for 20 seconds, the panel's window closes to free memory. Opening it again loads it fresh."],
      ["Where are my settings kept?", "In one file: %APPDATA%\\Armourless\\settings.json. Delete it to start over."],
    ],
  },
  {
    title: "Safety",
    items: [
      ["Can it damage my laptop?", "It only uses controls your laptop's firmware already offers. Fan curves can't go below the firmware's minimums, power caps only lower the limit, and risky changes ask first."],
      ["Does it collect anything?", "No. There is no account, no telemetry and no network traffic."],
      ["Is this a finished release?", <>Not yet. 0.1.0 is a preview. If something doesn't work, <a href={`${repo}/issues`} className="link">report it on GitHub</a> with your model name.</>],
    ],
  },
];

export default function Faq() {
  return (
    <main>
      <PageHead title="Questions, answered." />
      <div className="container-page">
        {groups.map((g) => (
          <section key={g.title} className="grid gap-8 border-t border-line py-14 first:border-t-0 md:grid-cols-[1fr_2fr]">
            <h2 className="text-2xl">{g.title}</h2>
            <div>
              {g.items.map(([q, a]) => (
                <details key={q} className="group border-b border-line first:border-t">
                  <summary className="flex cursor-pointer list-none items-center justify-between gap-6 py-5 text-[17px] font-semibold transition-colors duration-150 hover:text-white [&::-webkit-details-marker]:hidden">
                    {q}
                    <span className="text-xl font-normal text-dim group-open:hidden" aria-hidden>+</span>
                    <span className="hidden text-xl font-normal text-dim group-open:inline" aria-hidden>−</span>
                  </summary>
                  <p className="max-w-2xl pb-5 text-muted">{a}</p>
                </details>
              ))}
            </div>
          </section>
        ))}
      </div>
      <Closing />
    </main>
  );
}
