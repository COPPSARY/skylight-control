import type { Metadata } from "next";
import { Check, ChevronDown } from "lucide-react";
import { PageHead } from "@/components/page-head";
import { Closing } from "@/components/closing";
import { DeviceReports } from "@/components/device-reports";
import { supportedDevice } from "@/lib/site";

export const metadata: Metadata = { title: "Compatibility" };

const controls = [
  ["Fan mode", "Silent, Balanced, Turbo from the panel and Fn + F5"],
  ["M4 key", "Shows and hides the panel"],
  ["M3 key", "Microphone on and off"],
  ["Key indicator", "On-screen feedback for key presses"],
  ["Battery", "Level, health and capacity"],
  ["Charge limit", "60%, 80% and 100%"],
  ["GPU modes", "Eco, Standard, Ultimate"],
  ["Refresh rate and overdrive", "Built-in screen"],
  ["Fan curves", "Custom curves per mode"],
  ["Keyboard lighting", "Brightness, effects and colors"],
  ["Power cap", "45, 35 and 25 W"],
];

export default function Compatibility() {
  return (
    <main>
      <PageHead title="Compatibility" lead="Armourless requires Windows 11 x64 and the ASUS system control driver. Check confirmed devices or look up community reports for your model." />

      <section className="container-page py-14">
        <h2 className="text-3xl">Supported devices</h2>
        <div className="mt-8 border-y border-line">
          <div className="flex flex-wrap items-center justify-between gap-3 py-5">
            <h3 className="text-xl">{supportedDevice}</h3>
            <span className="inline-flex items-center gap-2 text-sm font-medium text-accent">
              <Check size={18} aria-hidden /> All {controls.length} controls confirmed
            </span>
          </div>
          <details className="group border-t border-line">
            <summary className="flex cursor-pointer list-none items-center gap-2 py-4 font-medium text-accent hover:text-accent-hover [&::-webkit-details-marker]:hidden">
              Tested controls <ChevronDown size={17} aria-hidden className="group-open:rotate-180" />
            </summary>
            <dl className="grid gap-x-12 pb-6 md:grid-cols-2">
              {controls.map(([control, description]) => (
                <div key={control} className="border-t border-line py-3">
                  <dt className="font-medium">{control}</dt>
                  <dd className="text-sm text-muted">{description}</dd>
                </div>
              ))}
            </dl>
          </details>
        </div>
      </section>

      <DeviceReports />
      <Closing />
    </main>
  );
}
