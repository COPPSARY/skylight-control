import type { Metadata } from "next";
import Link from "next/link";
import { PageHead } from "@/components/page-head";
import { Closing } from "@/components/closing";
import { release, repo, supportedDevice } from "@/lib/site";

export const metadata: Metadata = { title: "FAQ" };

const groups: { title: string; items: [string, React.ReactNode][] }[] = [
  {
    title: "Getting started",
    items: [
      ["Is it free?", "Yes. Armourless is free and open source under GPL-3.0-only. You can read the code, build it yourself and change it."],
      ["Why does Windows warn me?", <>The installer has no Windows publisher signature. Check its SHA-256 against the <Link href="/download" className="link">download page</Link>. If the file differs or its origin is unclear, do not run it.</>],
      ["Does it start with Windows?", "New installations open the panel at sign-in by default. You can turn off Run on startup in Details or the tray menu."],
      ["How do I update?", <>On v0.1.0, install <Link href="/download" className="link">v{release.version}</Link> once. On newer versions, choose Update at the top of the panel and confirm to download, verify and restart Armourless.</>],
      ["Which laptops does it support?", <>The {supportedDevice} is confirmed. See <Link href="/compatibility" className="link">supported devices</Link> for tested controls and how to find your model code.</>],
    ],
  },
  {
    title: "Using it",
    items: [
      ["Do I need to uninstall Armoury Crate?", "No. You can leave Armoury Crate installed. If a key triggers twice or a setting keeps changing, check whether another utility controls the same key or setting."],
      ["Can I switch to Armourless popups?", "In Details, find Hotkeys and popups under Background services. Use Armourless stops ASUS Optimization and sets it to Manual. Some ASUS shortcuts, including the touchpad toggle, may stop working. Choose Restore ASUS to switch back."],
      ["What does Overdrive do?", "It speeds up pixel changes to reduce motion blur. If moving objects leave bright trails, turn it off. Armourless remembers your choice and tries to restore it when the display wakes."],
      ["Can I use Armourless without an M4 key?", "Click the tray icon or press Ctrl + Shift + F12 to open the panel. Ctrl + Shift + F5 cycles fan modes. Details shows whether another app has claimed a shortcut."],
      ["Why is a control missing?", "Armourless checks which features your laptop exposes. Check Details for the detected hardware and available display modes. The BIOS and Drivers links open the ASUS support pages for recognized models."],
      ["Why does the panel take a moment to open sometimes?", "After it has been hidden for 20 seconds, the panel's window closes to free memory. Opening it again loads it fresh."],
      ["Where are my settings kept?", "In one file: %APPDATA%\\Armourless\\settings.json. Delete it to start over."],
    ],
  },
  {
    title: "Safety",
    items: [
      ["What should I check before switching GPU modes?", "Save your work. Eco can close apps using the discrete GPU. Switching to or from Ultimate requires a restart. Review the prompt before confirming."],
      ["Does it collect anything?", <>There is no account or telemetry. The app checks GitHub for updates. See the <Link href="/privacy" className="link">privacy policy</Link>.</>],
      ["Is this a finished release?", <>Armourless is still in early development. If something doesn't work, <a href={`${repo}/issues`} className="link">report it on GitHub</a> with your model name.</>],
    ],
  },
];

export default function Faq() {
  return (
    <main>
      <PageHead title="Frequently asked questions" />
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
                  <p className="max-w-2xl wrap-anywhere pb-5 text-muted">{a}</p>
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
