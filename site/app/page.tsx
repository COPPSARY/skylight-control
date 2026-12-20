import { Airflow } from "@/components/airflow";
import Link from "next/link";
import { ArrowRight, Download } from "lucide-react";
import { KeyDemo } from "@/components/key-demo";
import { Tabs } from "@/components/ui/tabs";
import { BentoCell, BentoGrid } from "@/components/ui/bento-grid";
import { Shot } from "@/components/shot";
import { Closing } from "@/components/closing";
import { GithubIcon } from "@/components/github-icon";
import { memory, release, repo } from "@/lib/site";

const figures = [
  [`${release.size}`, "installer"],
  [`~${memory.tray} MB`, "memory in the tray"],
  ["0", "services installed"],
  ["GPL-3.0", "open source"],
];

function TabBody({ src, alt, points }: { src: string; alt: string; points: [string, string][] }) {
  return (
    <div className="showcase grid items-center gap-10 md:grid-cols-[minmax(260px,340px)_1fr]">
      <Shot src={src} alt={alt} w={680} h={1000} className="w-full max-w-[360px]" />
      <dl className="max-w-md border-t border-line">
        {points.map(([k, v]) => (
          <div key={k} className="flex flex-wrap justify-between gap-2 border-b border-line py-3.5 text-[15px]">
            <dt className="text-muted">{k}</dt>
            <dd className="text-right">{v}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

export default function Home() {
  return (
    <main>
      <section className="container-page pb-16">
        <div className="hero">
          <div className="intro">
            <p className="eyebrow">Armourless / Windows 11</p>
            <h1>Your laptop.<br /><span>In balance.</span></h1>
            <p className="lead">Control fans, graphics, charging and lighting on your ASUS laptop from one <span className="whitespace-nowrap">{release.size}</span> panel.</p>
            <div className="flex flex-wrap items-center gap-3">
              <Link href="/download" className="btn-primary h-12 px-5"><Download size={18} /> Download for Windows</Link>
              <a href={repo} className="btn-secondary h-12 px-4"><GithubIcon size={17} /> Source</a>
            </div>
            <p className="mt-4 text-sm text-muted">v{release.version} preview · Free and open source · x64</p>
          </div>
          <Airflow />
        </div>
        <div id="demo">
          <KeyDemo />
        </div>
      </section>

      <section className="container-page">
        <div className="figures grid grid-cols-2 gap-px border-y border-line bg-line md:grid-cols-4">
          {figures.map(([n, label]) => (
            <div key={label} className="bg-bg px-6 py-7">
              <strong className="tnum block text-3xl font-semibold sm:text-4xl tracking-tight">{n}</strong>
              <span className="text-[15px] text-muted">{label}</span>
            </div>
          ))}
        </div>
      </section>

      <section className="container-page py-24">
        <h2 className="max-w-2xl text-4xl">One panel for every control.</h2>
        <div className="mt-10">
          <Tabs
            label="Panel controls"
            tabs={[
              { value: "fan", title: "Fan", content: <TabBody src="/shots/panel-turbo.png" alt="Fan mode set to Turbo" points={[["Modes", "Silent · Balanced · Turbo"], ["Switch with", "Fn + F5 or the panel"], ["Remembered", "Separately on battery and plugged in"], ["Custom curves", "Per mode, within firmware limits"]]} /> },
              { value: "gpu", title: "GPU", content: <TabBody src="/shots/confirm-gpu.png" alt="Confirmation before switching the GPU to Eco" points={[["Modes", "Eco · Standard · Ultimate"], ["Before switching", "Asks, and says what will close"], ["While switching", "Shows how long it takes"], ["Ultimate", "Takes effect after a restart"]]} /> },
              { value: "battery", title: "Battery", content: <TabBody src="/shots/panel.png" alt="Charge limit on hold at 80%" points={[["Charge limit", "60% · 80% · 100%"], ["Shown live", "Level, charging, on hold or low"], ["Health", "Real capacity against design capacity"], ["Restored", "At every start"]]} /> },
              { value: "lighting", title: "Lighting", content: <TabBody src="/shots/lighting.png" alt="Keyboard lighting sheet" points={[["Effects", "Static · Breathe · Cycle · Rainbow"], ["Colours", "10"], ["Speeds", "Slow · Medium · Fast"], ["Cycle effects", "Fn + F4"]]} /> },
            ]}
          />
        </div>
      </section>

      <section className="container-page border-t border-line py-24">
        <div className="flex flex-wrap items-end justify-between gap-6">
          <h2 className="max-w-2xl text-4xl">Fine-tune your setup.</h2>
          <Link href="/features" className="link">All features <ArrowRight size={16} /></Link>
        </div>
        <div className="mt-10">
          <BentoGrid>
            <BentoCell className="md:col-span-2 md:row-span-2" title="Fan curves" text="Drag eight points per fan. The firmware's minimums are drawn in and enforced.">
              <img src="/shots/details.png" alt="Details view with the fan curve editor" width={1400} height={1000} loading="lazy" className="w-full border-t border-line" />
            </BentoCell>
            <BentoCell title="Battery health" text="Real capacity against what it shipped with.">
              <img src="/shots/battery.png" alt="Battery level, health and capacity" width={662} height={254} loading="lazy" className="w-full" />
            </BentoCell>
            <BentoCell title="Power automation" text="Refresh rate and GPU can follow the charger.">
              <img src="/shots/automation.png" alt="Automation switches for plugging in and unplugging" width={662} height={252} loading="lazy" className="w-full" />
            </BentoCell>
            <BentoCell className="md:col-span-3" title="Every key tells you what changed" text="A brief indicator shows your new setting without interrupting your work.">
              <div className="grid w-full grid-cols-3 gap-4 px-6 pb-6 sm:grid-cols-6">
                {["balanced", "turbo", "silent", "mic", "lighting", "brightness"].map((n) => (
                  <img key={n} src={`/shots/osd-${n}.png`} alt="" width={320} height={320} loading="lazy" className="w-full rounded-[22%]" />
                ))}
              </div>
            </BentoCell>
          </BentoGrid>
        </div>
      </section>

      <section className="container-page border-t border-line py-24">
        <div className="grid items-center gap-10 md:grid-cols-2">
          <div>
            <p className="tnum text-7xl font-semibold tracking-tight md:text-8xl">~{memory.tray} MB</p>
            <p className="mt-3 text-muted">while it waits in the tray</p>
          </div>
          <div>
            <h2 className="text-3xl">Light enough to forget about.</h2>
            <p className="mt-4 max-w-md text-muted">When the panel is hidden, its window closes and the web engine shuts down. Only the small core that listens for your keys keeps running.</p>
            <Link href="/lightweight" className="link mt-6">How it stays light <ArrowRight size={16} /></Link>
          </div>
        </div>
      </section>

      <Closing />
    </main>
  );
}
