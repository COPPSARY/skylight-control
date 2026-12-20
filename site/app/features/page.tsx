import type { Metadata } from "next";
import { PageHead } from "@/components/page-head";
import { StickyScroll, type StickyItem } from "@/components/ui/sticky-scroll";
import { Closing } from "@/components/closing";

export const metadata: Metadata = { title: "Features" };

const P = (src: string, alt: string, w = 680, h = 1000) => ({ src: `/shots/${src}`, alt, w, h });

const items: StickyItem[] = [
  { n: "01", title: "Fan modes", text: "Silent for a quiet room, Turbo for a long render. Windows' own power mode follows along.", facts: [["Modes", "Silent · Balanced · Turbo"], ["Switch", "Fn + F5, or the panel"], ["On battery / plugged in", "Remembered separately"]], image: P("panel-silent.png", "Panel with the Silent fan mode selected") },
  { n: "02", title: "Fan curves", text: "Drag eight points for each fan, per mode. The area below the firmware's own minimum is marked and can't be used.", facts: [["Points", "8 per fan, 30–100 °C"], ["Fans", "CPU and GPU, together or apart"], ["Back to factory", "One click"]], image: P("details.png", "Details view with the fan curve editor", 1400, 1000) },
  { n: "03", title: "GPU modes", text: "Turn the discrete GPU off for battery life, or send the display straight to it for games. It asks first, every time.", facts: [["Modes", "Eco · Standard · Ultimate"], ["Eco", "Can close apps using the GPU"], ["Ultimate", "After a restart"]], image: P("confirm-gpu.png", "Confirmation before switching the GPU to Eco") },
  { n: "04", title: "Screen", text: "Pick the refresh rate your built-in screen supports, and panel overdrive for faster pixel response.", facts: [["Rates", "Whatever the panel offers"], ["Overdrive", "On or off"], ["On unplug", "Can drop to the lowest rate"]], image: P("panel.png", "Panel showing refresh rate and overdrive") },
  { n: "05", title: "Battery care", text: "Hold the charge at 60 or 80% when you're plugged in all day. See the real capacity and health.", facts: [["Charge limit", "60% · 80% · 100%"], ["Health", "Full capacity ÷ design capacity"], ["Status", "Charging, on hold, low"]], image: P("battery.png", "Battery level, health and capacity", 662, 254) },
  { n: "06", title: "Keyboard lighting", text: "Effects, colours and speed, applied as you tap. Brightness stays on its own row.", facts: [["Effects", "Static · Breathe · Cycle · Rainbow"], ["Colours", "10"], ["Speeds", "Slow · Medium · Fast"]], image: P("lighting.png", "Keyboard lighting sheet") },
  { n: "07", title: "Laptop keys", text: "The keys above and on the keyboard do what their icons say, with a tile in the middle of the screen to confirm.", facts: [["M4", "Show or hide the panel"], ["M3", "Microphone on or off"], ["Fn + F4 / Fn + F5", "Lighting effect / fan mode"], ["Ctrl + Shift + F12", "Panel, from any keyboard"]], image: P("osd-turbo.png", "Fan Mode: Turbo indicator tile", 320, 320) },
  { n: "08", title: "Plug in, unplug", text: "Each power source keeps its own fan mode. Refresh rate and GPU can switch with the charger too.", facts: [["Fan mode", "Per power source"], ["Refresh rate", "Optional"], ["GPU off on battery", "Optional, asks each time"]], image: P("automation.png", "Plug and unplug switches", 662, 252) },
  { n: "09", title: "Power cap", text: "Cap sustained power for a cooler, quieter laptop. A cap only ever lowers the limit.", facts: [["Caps", "45 · 35 · 25 W"], ["Per", "Fan mode"], ["Off", "Back to the laptop's own limit"]], image: P("details.png", "Sustained power cap control", 1400, 1000) },
];

export default function Features() {
  return (
    <main>
      <PageHead title="Everything it does." lead="Nine controls, each built on what your laptop's firmware already offers." />
      <div className="container-page pt-16">
        <StickyScroll items={items} />
      </div>
      <Closing />
    </main>
  );
}
