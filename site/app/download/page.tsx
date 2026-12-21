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
  ["Verify the installer", "The installer has no Windows publisher signature. Compare the SHA-256 hash before opening the file. If the hashes differ or you are unsure of the source, stop. Replace the file with a fresh copy from the official release."],
  ["Install for your account", "Open the verified installer and follow the prompts. New installations open the panel at sign-in by default. You can turn off Run on startup in Details or the tray menu."],
  ["Open the panel", "Press M4, click the tray icon or use Ctrl + Shift + F12. Open Details to check your model and available controls."],
];

export default function Download() {
  return (
    <main>
      <PageHead title="Download Armourless" lead="Manage fan modes, graphics, charging and lighting on supported ASUS laptops running Windows 11.">
        <p className="mt-5 max-w-2xl text-muted">Check <Link className="link" href="/compatibility">model compatibility</Link> before installing. The installer has no Windows publisher signature. See our <Link className="link" href="/code-signing">Code signing policy</Link> and <Link className="link" href="/privacy">Privacy policy</Link>.</p>
      </PageHead>

      <section className="container-page py-16">
        <div className="grid items-center gap-8 rounded-xl border border-line-strong bg-surface p-5 sm:p-8 md:grid-cols-[minmax(0,1fr)_auto]">
          <div>
            <h2 className="text-2xl">Armourless {release.version}</h2>
            <dl className="mt-5 grid grid-cols-2 gap-x-10 gap-y-3 lg:grid-cols-4">
              {[["Package", "Windows installer"], ["Size", release.size], ["System", "Windows 11, x64"], ["License", "GPL-3.0-only"]].map(([k, v]) => (
                <div key={k}><dt className="text-[13px] text-dim">{k}</dt><dd className="tnum text-[15px]">{v}</dd></div>
              ))}
            </dl>
          </div>
          <a href={downloadUrl} className="btn-primary h-12 justify-center px-6 text-base"><DownloadIcon size={18} /> Download installer</a>
        </div>
        <p className="mt-5 text-muted">Using v0.1.0? Run the v{release.version} installer once. If you have v0.1.1 or later, you can also choose Update in the panel when a newer version is available.</p>
        <p className="mt-5 text-sm text-muted">In PowerShell, run this command from your downloads folder and compare the result with the checksum below.</p>
        <code className="mt-2 block break-all text-sm">Get-FileHash .\{release.file} -Algorithm SHA256</code>
        <CopyHash value={release.sha256} />
      </section>

      <section id="install" className="container-page border-t border-line py-20">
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
                  <li>Fn+F2 and Fn+F3 now step from the keyboard brightness you selected in Armourless, even with ASUS Optimization running.</li>
                  <li>Armourless saves your Overdrive choice and reapplies it at startup and after the display wakes.</li>
                  <li>Choose which app handles hotkeys and popups in Details. Microphone popups now say Muted or Unmuted.</li>
                  <li>Unplugging the charger now shows the power notification even when Armourless prompts you about GPU Eco mode.</li>
                </ul>
              ),
            },
          ]}
        />
      </section>

      <section className="container-page grid gap-12 border-t border-line py-20 md:grid-cols-2">
        <div>
          <h2 className="text-2xl">Uninstall</h2>
          <p className="mt-3 max-w-md text-[15px] text-muted">Windows Settings → Apps → Installed apps → Armourless → Uninstall. Some hardware settings can persist after removal. Restore your preferred settings before uninstalling.</p>
          <h2 className="mt-10 text-2xl">Every release</h2>
          <a href={`${repo}/releases`} className="link mt-3">All releases on GitHub</a>
        </div>
        <CodeBlock label="Build from source" code={`git clone ${repo}\ncd Armourless\nnpm ci\nnpm run tauri build`} />
      </section>
    </main>
  );
}
