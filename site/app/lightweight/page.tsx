import type { Metadata } from "next";
import { PageHead } from "@/components/page-head";
import { Closing } from "@/components/closing";
import { memory, release } from "@/lib/site";

export const metadata: Metadata = { title: "Lightweight" };

const rows: [string, number, string][] = [
  ["Waiting in the tray", memory.tray, "It listens for keys and changes"],
  ["Panel open", memory.open, "With all of its glass"],
  ["Panel open in 0.1", memory.before, "Before it was written again without a web engine"],
];
const max = memory.before;

export default function Lightweight() {
  return (
    <main>
      <PageHead title="Memory and disk usage" lead="Measured on Windows 11. Version 0.2.0 was written again as a native program, with no web engine inside." />

      <section className="container-page grid gap-12 py-20 md:grid-cols-[5fr_7fr]">
        <div>
          <p className="tnum text-6xl lg:text-8xl font-semibold tracking-tight">~{memory.tray} MB</p>
          <p className="mt-3 text-lg text-muted">of private memory after half an hour of use, with the panel closed.</p>
        </div>
        <div className="space-y-8 self-center">
          {rows.map(([label, mb, note]) => (
            <div key={label}>
              <div className="flex items-baseline justify-between gap-4">
                <span className="font-medium">{label}</span>
                <span className="tnum text-lg font-semibold">~{mb} MB</span>
              </div>
              <div className="mt-2 h-2 rounded bg-surface-2">
                <div className="h-2 rounded bg-accent" style={{ width: `${Math.max(2, (mb / max) * 100)}%` }} />
              </div>
              <p className="mt-2 text-sm text-dim">{note}</p>
            </div>
          ))}
        </div>
      </section>

      <section className="container-page border-t border-line py-20">
        <h2 className="text-3xl">How it stays light</h2>
        <ol className="mt-10 grid gap-8 md:grid-cols-3">
          {[
            ["Native all the way", "One Rust program talks to the laptop and draws the panel. There is no web page inside."],
            ["It draws when something moves", "A still panel costs nothing. When you close it, its pictures are given back."],
            ["Updates in the panel", "It checks GitHub for updates without a background service. You decide when to update."],
          ].map(([t, d], i) => (
            <li key={t} className="border-t border-line-strong pt-5">
              <span className="font-mono text-sm text-dim">0{i + 1}</span>
              <h3 className="mt-3 text-lg">{t}</h3>
              <p className="mt-2 text-[15px] text-muted">{d}</p>
            </li>
          ))}
        </ol>
      </section>

      <section className="container-page border-t border-line py-20">
        <div className="grid grid-cols-2 gap-px border-y border-line bg-line md:grid-cols-4">
          {[[`${release.size}`, "installer"], [`${memory.disk} MB`, "on disk"], [`~${memory.tray} MB`, "in the tray"], [`~${memory.open} MB`, "panel open"]].map(([n, l]) => (
            <div key={l} className="bg-bg px-2 sm:px-6 py-7">
              <strong className="tnum block text-2xl font-semibold sm:text-3xl tracking-tight">{n}</strong>
              <span className="text-[15px] text-muted">{l}</span>
            </div>
          ))}
        </div>
        <p className="mt-6 max-w-2xl text-sm text-dim">Private memory of the program, read from Windows. Yours can differ with the screen and the number of accessories.</p>
      </section>

      <Closing />
    </main>
  );
}
