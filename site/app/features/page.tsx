import type { Metadata } from "next";
import { PageHead } from "@/components/page-head";
import Link from "next/link";
import { ChevronDown } from "lucide-react";
import { Facts } from "@/components/facts";
import { Closing } from "@/components/closing";

export const metadata: Metadata = { title: "Features" };

const P = (src: string, alt: string, w = 928, h = 1280) => ({ src: `/shots/${src}`, alt, w, h });

const items: { n: string; title: string; text: string; facts: [string, string][]; image: ReturnType<typeof P> }[] = [
  { n: "01", title: "Fan modes", text: "Silent for a quiet room, Turbo for a long render. Windows' own power mode follows along.", facts: [["Modes", "Silent · Balanced · Turbo"], ["Switch", "Fn + F5, or the panel"], ["On battery / plugged in", "Remembered separately"]], image: P("panel-silent.png", "Panel with the Silent fan mode selected", 888, 1296) },
  { n: "02", title: "Fan curves", text: "Drag eight points for each fan, per mode. The area below the firmware's own minimum is marked and can't be used.", facts: [["Points", "8 per fan, 30–100 °C"], ["Fans", "CPU and GPU, together or apart"], ["Back to factory", "One click"]], image: P("details.png", "Details view with the fan curve editor") },
  { n: "03", title: "GPU modes", text: "Turn the discrete GPU off for battery life, or send the display straight to it for games. Save your work before switching modes.", facts: [["Modes", "Eco · Standard · Ultimate"], ["Eco", "Can close apps using the GPU"], ["Ultimate", "After a restart"]], image: P("confirm-gpu.png", "Confirmation before switching the GPU to Eco", 888, 1296) },
  { n: "04", title: "Screen", text: "Pick the refresh rate your built-in screen supports, and panel overdrive for faster pixel response.", facts: [["Rates", "Detected display modes"], ["Overdrive", "On or off"], ["On unplug", "Can drop to the lowest rate"]], image: P("panel.png", "Panel showing refresh rate and overdrive", 888, 1296) },
  { n: "05", title: "Battery care", text: "Hold the charge at 60 or 80% when you're plugged in all day. See the real capacity and health.", facts: [["Charge limit", "60% · 80% · 100%"], ["Health", "Full capacity ÷ design capacity"], ["Status", "Charging, on hold, low"]], image: P("info.png", "Battery level, health and capacity") },
  { n: "06", title: "Keyboard lighting", text: "Choose an effect and adjust its color or speed where supported. Set brightness separately.", facts: [["Effects", "Static · Breathe · Cycle · Rainbow"], ["Colors", "10, or any other"], ["Speeds", "Slow · Medium · Fast"]], image: P("lighting.png", "Keyboard light with its effects and colours") },
  { n: "07", title: "Laptop keys", text: "Use the dedicated keys or global shortcuts. A brief on-screen indicator confirms mode changes.", facts: [["M4", "Show or hide the panel"], ["M3", "Microphone on or off"], ["Fn + F4 / Fn + F5", "Lighting effect / fan mode"], ["Ctrl + Shift + F12", "Panel, from any keyboard"]], image: P("osd-turbo.png", "The message that says Turbo", 575, 95) },
  { n: "08", title: "Power automation", text: "Each power source keeps its own fan mode. Refresh rate and GPU can switch with the charger too.", facts: [["Fan mode", "Per power source"], ["Refresh rate", "Optional"], ["GPU off on battery", "Optional, asks each time"]], image: P("automation.png", "Plug and unplug switches") },
  { n: "09", title: "Power cap", text: "Cap sustained power for a cooler, quieter laptop. A cap only ever lowers the limit.", facts: [["Caps", "45 · 35 · 25 W"], ["Per", "Fan mode"], ["Off", "Back to the laptop's own limit"]], image: P("details.png", "Sustained power cap control") },
];

export default function Features() {
  return (
    <main>
      <PageHead title="Features" lead="Explore the panel and its shortcuts. Available controls depend on your model and firmware." />
      <div className="container-page pb-16">
        {items.map(({ n, title, text, facts, image }, index) => (
          <details key={n} open={index === 0} className="group border-b border-line">
            <summary className="flex cursor-pointer list-none items-center gap-5 py-6 hover:text-accent [&::-webkit-details-marker]:hidden">
              <span className="font-mono text-sm text-dim">{n}</span>
              <h2 className="text-2xl">{title}</h2>
              <ChevronDown aria-hidden className="ml-auto text-muted group-open:rotate-180" size={20} />
            </summary>
            <div className="grid items-start gap-8 pb-10 md:grid-cols-2 md:gap-16">
              <div>
                <p className="mb-6 text-lg text-muted">{text}</p>
                <Facts rows={facts} />
              </div>
              <img src={image.src} alt={image.alt} width={image.w} height={image.h} loading="lazy"
                className="max-h-[440px] w-auto justify-self-center rounded-xl border border-line-strong" />
            </div>
          </details>
        ))}
        <section className="pt-14">
          <h2 className="text-3xl">Inside Details</h2>
          <div className="mt-8 grid gap-8 md:grid-cols-3">
            <div><h3 className="text-lg">Live readings</h3><p className="mt-3 text-muted">Check CPU and GPU temperatures, fan speeds and battery health when the sensors report them.</p></div>
            <div><h3 className="text-lg">Model and support</h3><p className="mt-3 text-muted">Find your model and display modes. For recognized models, BIOS and Drivers open the corresponding ASUS support pages.</p></div>
            <div><h3 className="text-lg">Startup and services</h3><p className="mt-3 text-muted">Choose whether to open the panel at sign-in. Review the services of your laptop's maker and the effect of stopping each supported service.</p></div>
          </div>
          <Link className="link mt-8" href="/compatibility">Check supported devices</Link>
        </section>
      </div>
      <Closing />
    </main>
  );
}
