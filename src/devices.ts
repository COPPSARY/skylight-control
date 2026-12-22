import { useAudio } from "./AudioPane";
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { call, native } from "./api";

export type Rules = { sync: boolean; dim: boolean; notify: boolean; profile: number | null };
export type Accessory = {
  id: string;
  model: string;
  kind: "mouse" | "keyboard";
  connection: string;
  revision: string;
  battery: number | null;
  charging: boolean;
  profiles: number;
  capabilities: string[];
  rules: Rules;
  error: string | null;
};
export type Light = { effect: string; color: number[]; speed: number; brightness: number; keys: number[][] };
export type MouseConfig = { dpi: number[]; active: number; polling: number; snapping: boolean; lift: number };
export type Profile = {
  profile: number;
  sleep: number;
  low: number | null;
  light: Light | null;
  mouse: MouseConfig | null;
  bindings: Record<string, string>;
  oled: boolean | null;
  oledBrightness: number | null;
  animation: number | null;
};
export const defaultLight: Light = { effect: "Static", color: [74, 164, 255], speed: 1, brightness: 75, keys: [] };
export const defaultMouse: MouseConfig = { dpi: [400, 800, 1600, 3200], active: 2, polling: 1000, snapping: false, lift: 0 };
const emptyRules: Rules = { sync: false, dim: false, notify: false, profile: null };
const shared = ["sleep", "lighting", "profiles", "battery", "threshold", "mapping"];
const demo: Accessory[] = [
  {
    id: "ace",
    model: "ROG Harpe Ace Mini",
    kind: "mouse",
    connection: "Omni 2.4 GHz",
    revision: "0100",
    battery: 82,
    charging: false,
    profiles: 5,
    capabilities: [...shared, "dpi", "sensor", "polling"],
    rules: { ...emptyRules },
    error: null,
  },
  {
    id: "azoth",
    model: "ROG Azoth",
    kind: "keyboard",
    connection: "USB",
    revision: "0100",
    battery: 65,
    charging: true,
    profiles: 6,
    capabilities: [...shared, "perKey", "oled"],
    rules: { ...emptyRules },
    error: null,
  },
  {
    id: "viper",
    model: "Razer Viper Ultimate",
    kind: "mouse",
    connection: "2.4 GHz",
    revision: "0100",
    battery: 73,
    charging: false,
    profiles: 1,
    capabilities: ["razer", "dpi", "polling", "lighting", "battery"],
    rules: { ...emptyRules },
    error: null,
  },
];
const demoSlots = new Map<string, Profile>();
const demoBackups = new Map<string, Profile>();
const demoActive = new Map<string, number>();

export async function devicesApi<T>(
  cmd: string,
  args: { id?: string; config?: Profile; base?: Profile; slot?: number; rules?: Rules } = {},
): Promise<T> {
  if (native) return call<T>(cmd, args);
  await new Promise((r) => setTimeout(r, 120));
  if (cmd === "list_devices") return structuredClone(demo) as T;
  const d = demo.find((d) => d.id === args.id)!;
  const slot = demoActive.get(d.id) ?? 0;
  const key = d.id + slot;
  const mouse = d.kind === "mouse";
  const current: Profile = demoSlots.get(key) ?? {
    profile: slot,
    sleep: 5,
    low: 20,
    light: defaultLight,
    mouse: d.id === "viper" ? { ...defaultMouse, dpi: [800, 800], active: 0 } : mouse ? defaultMouse : null,
    bindings: {},
    oled: mouse ? null : true,
    oledBrightness: mouse ? null : 75,
    animation: mouse ? null : 0,
  };
  if (cmd === "apply_device") {
    if (slot === args.config!.profile) demoSlots.set(key, structuredClone(args.config!));
    else demoActive.set(d.id, args.config!.profile);
    return devicesApi<T>("read_device", { id: d.id });
  }
  if (cmd === "set_device_rules") {
    d.rules = args.rules!;
    return structuredClone(d.rules) as T;
  }
  if (cmd === "backup_profile") {
    demoBackups.set(key, structuredClone(current));
    return slot as T;
  }
  if (cmd === "load_profile") {
    if (!demoBackups.has(key)) throw Error("No backup for this profile.");
    return structuredClone(demoBackups.get(key)) as T;
  }
  return structuredClone(current) as T;
}
export function useDevices() {
  const [devices, set] = useState<Accessory[]>([]);
  const [error, fail] = useState("");
  useEffect(() => {
    let live = true;
    const update = (items?: Accessory[]) => {
      if (live && Array.isArray(items)) {
        set(items);
        fail("");
      }
    };
    const refresh = () =>
      devicesApi<Accessory[]>("list_devices")
        .then(update)
        .catch((e) => fail(String(e)));
    const subs = native
      ? ["device-connection", "device-battery"].map((name) => listen<Accessory[]>(name, (e) => update(e.payload)))
      : [];
    Promise.all(subs)
      .then(refresh)
      .catch((e) => fail(String(e)));
    return () => {
      live = false;
      subs.forEach((sub) => sub.then((off) => off()));
    };
  }, []);
  const sound = useAudio();
  return { devices, error, set, ...sound, count: devices.length + sound.audio.filter((d) => d.kind !== "audio").length };
}
