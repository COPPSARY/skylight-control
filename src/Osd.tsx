import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Moon, Scale, Zap, Monitor, Keyboard, TriangleAlert, Plug, BatteryMedium, Palette, Mic, MicOff, Sun, Download, BatteryLow, type LucideIcon } from "lucide-react";
import { call, native } from "./api";

type Osd = { kind: "mode" | "display" | "keyboard" | "power" | "lighting" | "mic" | "brightness" | "error" | "updates" | "low"; label: string; value: number };

const MODE: Record<number, [LucideIcon, string]> = { 2: [Moon, "#0a84ff"], 0: [Scale, "#5e5ce6"], 1: [Zap, "#ff9f0a"] };

function look(o: Osd): [LucideIcon, string, string] {
  if (o.kind === "updates") return [Download, "#40c8e0", "ASUS updates"];
  if (o.kind === "low") return [BatteryLow, "#ffb340", "Accessory battery"];
  if (o.kind === "mode") return [...(MODE[o.value] ?? MODE[0]), "Fan Mode"];
  if (o.kind === "power") return o.value ? [Plug, "#30d158", "Power"] : [BatteryMedium, "#636366", "Power"];
  if (o.kind === "mic") return o.value ? [MicOff, "#ff453a", "Microphone"] : [Mic, "#30d158", "Microphone"];
  if (o.kind === "brightness") return [Sun, "#ffd60a", "Brightness"];
  if (o.kind === "lighting") return [Palette, "#af52de", "Keyboard lighting"];
  if (o.kind === "display") return [Monitor, "#40c8e0", "Refresh rate"];
  if (o.kind === "keyboard") return [Keyboard, o.value ? "#ffd60a" : "#636366", "Keyboard"];
  return [TriangleAlert, "#ff453a", "Couldn't change"];
}

/** Hotkey indicator: a glass tile in the centre of the screen. */
export function OsdView() {
  const [o, setO] = useState<Osd | null>(null);
  const [shown, setShown] = useState(false);
  useEffect(() => {
    if (!native) {
      // Browser preview (website screenshots): #osd?kind:label:value
      const [kind, label, value] = decodeURIComponent(location.search.slice(1)).split(":");
      if (kind) (setO({ kind: kind as Osd["kind"], label, value: Number(value) }), setShown(true));
      return;
    }
    call<Osd | null>("osd_last").then((x) => x && (setO(x), setShown(true)));
    const a = listen<Osd>("osd", (e) => (setO(e.payload), setShown(true)));
    const b = listen("osd-hide", () => setShown(false));
    return () => void [a, b].forEach((p) => p.then((f) => f()));
  }, []);
  if (!o) return null;
  const [Icon, color, title] = look(o);
  const [label, ...changes] = o.kind === "power" ? o.label.split(" · ") : [o.label];
  return (
    <div className={`osd${shown ? " in" : ""}`} role="status">
      <span className="osd-icon" style={{ color }}>
        <Icon size={44} strokeWidth={1.8} />
      </span>
      <strong>
        {label}
        {changes.length > 0 && <span className="osd-changes">{changes.join(" · ")}</span>}
      </strong>
      <small>{title}</small>
      {(o.kind === "brightness" || o.kind === "keyboard") && (
        <span className="osd-bar"><span style={{ width: `${o.kind === "brightness" ? o.value : (o.value / 3) * 100}%`, background: color }} /></span>
      )}
    </div>
  );
}
