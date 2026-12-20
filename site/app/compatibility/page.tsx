import type { Metadata } from "next";
import { PageHead } from "@/components/page-head";
import { Closing } from "@/components/closing";
import { repo } from "@/lib/site";

export const metadata: Metadata = { title: "Compatibility" };

type S = "works" | "verifying";
const rows: [string, string, S][] = [
  ["Fan mode", "Silent, Balanced, Turbo from the panel and Fn + F5", "works"],
  ["M4 key", "Shows and hides the panel", "works"],
  ["M3 key", "Microphone on and off", "works"],
  ["Key indicator", "Tile in the middle of the screen", "works"],
  ["Battery", "Level, health and capacity", "works"],
  ["Charge limit", "60, 80 and 100%", "verifying"],
  ["GPU modes", "Eco, Standard, Ultimate", "verifying"],
  ["Refresh rate and overdrive", "Built-in screen", "verifying"],
  ["Fan curves", "Custom curves per mode", "verifying"],
  ["Keyboard lighting", "Brightness, effects and colours", "verifying"],
  ["Power cap", "45, 35 and 25 W", "verifying"],
];

function Status({ s }: { s: S }) {
  return (
    <span className="inline-flex items-center gap-2 whitespace-nowrap text-sm font-semibold">
      <span className={`h-2 w-2 rounded-full ${s === "works" ? "bg-ok" : "bg-warn"}`} aria-hidden />
      {s === "works" ? "Works" : "Being verified"}
    </span>
  );
}

export default function Compatibility() {
  return (
    <main>
      <PageHead title="Built on a real laptop." lead="Developed and tested on an ROG Zephyrus M16 (GU604VI) running Windows 11. Here is exactly what has been checked on it." />

      <section className="container-page py-16">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-[15px]">
            <thead>
              <tr className="border-b border-line-strong text-[13px] text-dim">
                <th className="py-3 pr-4 font-semibold">Control</th>
                <th className="hidden py-3 pr-4 font-semibold sm:table-cell">What</th>
                <th className="py-3 font-semibold">GU604VI</th>
              </tr>
            </thead>
            <tbody>
              {rows.map(([c, w, s]) => (
                <tr key={c} className="border-b border-line">
                  <td className="py-3.5 pr-4 font-medium">{c}</td>
                  <td className="hidden py-3.5 pr-4 text-muted sm:table-cell">{w}</td>
                  <td className="py-3.5"><Status s={s} /></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <p className="mt-4 text-sm text-dim">Being verified: built and working in testing, not yet confirmed on the laptop itself.</p>
      </section>

      <section className="container-page grid gap-10 border-t border-line py-20 md:grid-cols-3">
        <div>
          <h2 className="text-xl">Other models</h2>
          <p className="mt-2 text-[15px] text-muted">Recent ROG and TUF laptops use the same system driver and should work. They haven't been tested yet.</p>
        </div>
        <div>
          <h2 className="text-xl">Requirements</h2>
          <p className="mt-2 text-[15px] text-muted">Windows 11, 64-bit, with the ASUS system control driver that ships with these laptops. Windows 10 is untested.</p>
        </div>
        <div>
          <h2 className="text-xl">Tried it on yours?</h2>
          <p className="mt-2 text-[15px] text-muted">Tell us what worked and what didn't, with your model name.</p>
          <a href={`${repo}/issues`} className="link mt-3">Report on GitHub</a>
        </div>
      </section>

      <Closing />
    </main>
  );
}
