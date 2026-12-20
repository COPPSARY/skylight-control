import Link from "next/link";
import type { Metadata } from "next";
import { Download as DownloadIcon } from "lucide-react";
import { PageHead } from "@/components/page-head";
import { CopyHash } from "@/components/copy-hash";
import { CodeBlock } from "@/components/ui/code-block";
import { Timeline } from "@/components/ui/timeline";
import { downloadUrl, release, repo } from "@/lib/site";

export const metadata: Metadata = { title: "Download" };

const steps: [string, React.ReactNode][] = [
  ["Verify the installer", "This preview is unsigned. Compare the SHA-256 hash before opening the file. If the hashes differ or you are unsure of the source, stop. Replace the file with a fresh copy from the official release."],
  ["Install for your account", "Open the verified installer and follow the prompts. Armourless installs for your Windows account."],
  ["Press M4", "The panel opens at the edge of the screen. Press M4 again, or click away, to hide it."],
];

export default function Download() {
  return (
    <main>
      <PageHead title="Download Armourless" lead="Manage fan modes, graphics, charging and lighting on supported ASUS laptops running Windows 11.">
        <p className="mt-5 max-w-2xl text-muted">The preview is unsigned. Armourless is seeking Windows code signing through the SignPath Foundation. See our <Link className="link" href="/code-signing">Code signing policy</Link> and <Link className="link" href="/privacy">Privacy policy</Link>.</p>
      </PageHead>

      <section className="container-page py-16">
        <div className="grid items-center gap-8 rounded-xl border border-line-strong bg-surface p-5 sm:p-8 md:grid-cols-[1fr_auto]">
          <div>
            <h2 className="text-2xl">Armourless {release.version} <span className="ml-2 align-middle text-sm font-medium text-warn">Preview</span></h2>
            <dl className="mt-5 grid grid-cols-2 gap-x-10 gap-y-3 sm:grid-cols-4">
              {[["File", release.file.replace("Armourless_", "").replace("_x64-setup", " setup")], ["Size", release.size], ["System", "Windows 11, x64"], ["License", "GPL-3.0"]].map(([k, v]) => (
                <div key={k}><dt className="text-[13px] text-dim">{k}</dt><dd className="tnum text-[15px]">{v}</dd></div>
              ))}
            </dl>
          </div>
          <a href={downloadUrl} className="btn-primary h-12 justify-center px-6 text-base"><DownloadIcon size={18} /> Download installer</a>
        </div>
        <CopyHash value={release.sha256} />
      </section>

      <section className="container-page border-t border-line py-20">
        <h2 className="text-3xl">Install in three steps</h2>
        <ol className="mt-10 grid gap-8 md:grid-cols-3">
          {steps.map(([t, d], i) => (
            <li key={t} className="border-t border-line-strong pt-5">
              <span className="font-mono text-sm text-dim">0{i + 1}</span>
              <h3 className="mt-3 text-lg">{t}</h3>
              <p className="mt-2 text-[15px] text-muted">{d}</p>
            </li>
          ))}
        </ol>
      </section>

      <section className="container-page grid gap-12 border-t border-line py-20 md:grid-cols-[1fr_2fr]">
        <h2 className="text-3xl">Release notes</h2>
        <Timeline
          entries={[
            {
              title: release.version,
              date: release.date,
              content: (
                <ul className="list-disc space-y-2 pl-5 text-[15px] text-muted marker:text-dim">
                  <li><b className="font-medium text-fg">First preview.</b> Tested on the ROG Zephyrus M16 (GU604VI).</li>
                  <li>Fan modes, custom fan curves and a sustained power cap, per mode.</li>
                  <li>GPU modes, refresh rate and overdrive, charge limit and battery health.</li>
                  <li>Keyboard brightness, colours and effects.</li>
                  <li>M3, M4, Fn + F4 and Fn + F5, with an indicator in the middle of the screen.</li>
                  <li>Fan mode, refresh rate and GPU can follow the charger.</li>
                  <li>About 6 MB of memory while hidden in the tray.</li>
                </ul>
              ),
            },
          ]}
        />
      </section>

      <section className="container-page grid gap-12 border-t border-line py-20 md:grid-cols-2">
        <div>
          <h2 className="text-2xl">Uninstall</h2>
          <p className="mt-3 max-w-md text-[15px] text-muted">Windows Settings → Apps → Installed apps → Armourless → Uninstall. Your laptop's own settings stay as they were last set.</p>
          <h2 className="mt-10 text-2xl">Every release</h2>
          <a href={`${repo}/releases`} className="link mt-3">All releases on GitHub</a>
        </div>
        <CodeBlock label="Build from source" code={`git clone ${repo}\ncd Armourless\nnpm ci\nnpm run tauri build`} />
      </section>
    </main>
  );
}
