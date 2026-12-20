import type { Metadata } from "next";
import { PageHead } from "@/components/page-head";
import { Facts } from "@/components/facts";
import { CodeBlock } from "@/components/ui/code-block";
import { Closing } from "@/components/closing";
import { release, repo } from "@/lib/site";

export const metadata: Metadata = { title: "Safety" };

export default function Safety() {
  return (
    <main>
      <PageHead title="Hardware safety" lead="Save your work before changing graphics modes. Switching to Eco can close apps that use the discrete GPU. Ultimate requires a restart." />

      <section className="container-page grid items-center gap-12 py-20 md:grid-cols-2">
        <div>
          <span className="font-mono text-sm text-dim">01</span>
          <h2 className="mt-3 text-3xl">Confirmation prompts</h2>
          <p className="mt-4 max-w-md text-[17px] text-muted">Anything that can close apps, needs a restart or limits performance asks first and says exactly what will happen. Approving once doesn't approve the next time.</p>
          <Facts className="mt-6 max-w-md" rows={[["GPU modes", "Asks before manual changes"], ["Power cap", "Asks before manual changes"], ["Stopping a service", "Asks before manual changes"], ["GPU off on unplug", "Asks each time it happens"]]} />
        </div>
        <img src="/shots/confirm-gpu.png" alt="Confirmation before turning off the discrete GPU" width={680} height={1000} className="w-full max-w-[360px] justify-self-center rounded-xl border border-line-strong" />
      </section>

      <section className="container-page border-t border-line py-20">
        <span className="font-mono text-sm text-dim">02</span>
        <h2 className="mt-3 text-3xl">Firmware limits</h2>
        <div className="mt-8 grid gap-x-16 md:grid-cols-2">
          <Facts rows={[["Fan curves", "Never below the firmware's minimum"], ["Fan curve shape", "Never drops as it gets hotter"], ["Power cap", "Only ever lowers the limit"]]} />
          <Facts rows={[["Charge limit", "60% · 80% · 100%"], ["How", "Only through the laptop's own driver"], ["Settings", "Saved preferences reapply at startup"]]} />
        </div>
      </section>

      <section className="container-page border-t border-line py-20">
        <span className="font-mono text-sm text-dim">03</span>
        <h2 className="mt-3 text-3xl">Background activity</h2>
        <div className="mt-8 grid gap-10 md:grid-cols-3">
          {[
            ["Update checks", "From 0.1.1, Armourless checks GitHub for new releases and asks before downloading an update."],
            ["No account, no telemetry", "Hardware preferences stay on your laptop."],
            ["Your services stay", "Vendor background services keep running unless you choose to stop one in Details. You can restart it there."],
          ].map(([t, d], i) => (
            <div key={t}>
              <h3 className="text-lg">{t}</h3>
              <p className="mt-2 text-[15px] text-muted">{d}</p>
              {i === 1 && <code className="mt-2 block break-all font-mono text-sm text-fg">%APPDATA%\Armourless\settings.json</code>}
            </div>
          ))}
        </div>
      </section>

      <section className="container-page border-t border-line py-20">
        <span className="font-mono text-sm text-dim">04</span>
        <h2 className="mt-3 text-3xl">Verify the installer</h2>
        <p className="mt-4 max-w-2xl text-[17px] text-muted">Every line is public under GPL-3.0-only. Compare the installer's fingerprint with the one below, or build it from source.</p>
        <div className="mt-8 grid gap-6 md:grid-cols-2">
          <CodeBlock label="PowerShell" code={`Get-FileHash .\\${release.file}\n# ${release.sha256}`} />
          <CodeBlock label="Build from source" code={`git clone ${repo}\ncd Armourless\nnpm ci\nnpm run tauri build`} />
        </div>
      </section>

      <Closing />
    </main>
  );
}
