import Link from "next/link";
import { ArrowRight, BatteryCharging, Cpu, Download, Fan, Keyboard, Monitor, Plug } from "lucide-react";
import { KeyDemo } from "@/components/key-demo";
import { GithubIcon } from "@/components/github-icon";
import { memory, release, repo, supportedDevice } from "@/lib/site";

const controls = [
  [Fan, "Fans and power", "Switch between Silent, Balanced and Turbo. Set a fan curve and sustained power cap for each mode."],
  [Cpu, "Graphics", "Use Eco to turn off the discrete GPU, Standard for hybrid graphics or Ultimate for a direct connection to the display."],
  [BatteryCharging, "Battery care", "Limit charging to 60%, 80% or 100%. Check how much capacity your battery holds compared with its original rating."],
  [Monitor, "Display", "Choose a refresh rate for the built-in screen and toggle panel overdrive where available."],
  [Keyboard, "Keyboard", "Adjust backlight brightness, color and effects. Use the laptop keys to switch modes or mute the microphone."],
  [Plug, "Power automation", "Keep separate fan modes for battery and AC power. Let the refresh rate follow the charger and get a prompt for Eco when you unplug."],
] as const;

export default function Home() {
  return (
    <main>
      <section className="hero container-page">
        <div>
          <p className="mb-4 text-sm font-medium text-accent">Open source for Windows</p>
          <h1>Skylight Control</h1>
          <p className="mt-5 max-w-[480px] text-lg leading-relaxed text-muted sm:text-xl">
            Your laptop’s fans, graphics, battery and lights in one small panel. It works on its own, and together with Skylight.
          </p>
          <div className="mt-8 flex flex-wrap gap-3">
            <Link href="/download" className="btn-primary h-12"><Download size={18} /> Download for Windows</Link>
            <a href={repo} className="btn-secondary h-12"><GithubIcon size={17} /> GitHub</a>
          </div>
          <p className="mt-4 text-sm text-muted">v{release.version} · {release.size} · x64 · Free</p>
          <Link href="/compatibility" className="link mt-7 text-sm">Check compatibility <ArrowRight size={16} /></Link>
        </div>
        <KeyDemo />
      </section>

      <section className="container-page border-t border-line py-20">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <h2 className="text-4xl">Laptop controls</h2>
          <Link href="/features" className="link">All features <ArrowRight size={16} /></Link>
        </div>
        <p className="mt-3 text-muted">Available settings depend on your model and firmware.</p>
        <div className="mt-12 grid gap-x-12 gap-y-10 sm:grid-cols-2 lg:grid-cols-3">
          {controls.map(([Icon, title, text]) => (
            <article key={title}>
              <h3 className="flex items-center gap-3 text-xl"><Icon className="text-accent" size={21} strokeWidth={1.7} />{title}</h3>
              <p className="mt-3 text-muted">{text}</p>
            </article>
          ))}
        </div>
      </section>

      <section className="container-page grid items-center gap-10 border-t border-line py-20 md:grid-cols-2">
        <img src="/shots/details.png" alt="The Details panel with CPU and GPU fan curves" width={928} height={1280} loading="lazy" className="w-full max-w-[400px] justify-self-center rounded-xl border border-line-strong" />
        <div className="max-w-md justify-self-center">
          <h2 className="text-3xl">A closer look at cooling</h2>
          <p className="mt-4 text-muted">Open Details to check temperatures and fan speeds. On supported laptops, drag eight points on each curve to choose how fast the fans run as temperatures rise.</p>
          <p className="mt-4 text-muted">The editor marks the minimum speeds set by your firmware. You can restore the factory curves at any time.</p>
          <Link href="/safety" className="link mt-5">Hardware limits and safeguards <ArrowRight size={16} /></Link>
        </div>
      </section>

      <section className="container-page grid gap-10 border-t border-line py-20 md:grid-cols-2 md:gap-20">
        <div>
          <h2 className="text-3xl">Before you install</h2>
          <p className="mt-4 text-muted">Fans, graphics and lighting work on ASUS ROG and TUF laptops for now. Other makers are being built. The {supportedDevice} is the one it is tested on. The installer is unsigned, so check its SHA-256 before opening it.</p>
          <Link href="/download" className="link mt-5">Download and setup <ArrowRight size={16} /></Link>
        </div>
        <div>
          <h2 className="text-3xl">Running in the tray</h2>
          <p className="mt-4 text-muted">Press M4 or click the tray icon to open the panel. It uses about {memory.open} MB while the panel is open, and about {memory.tray} MB while it waits in the tray.</p>
          <Link href="/lightweight" className="link mt-5">Memory and disk usage <ArrowRight size={16} /></Link>
        </div>
      </section>
    </main>
  );
}
