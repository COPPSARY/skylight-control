import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Report } from "./HardwareUpdates";

export type Gpu = "eco" | "standard" | "ultimate";
export type State = {
  model: string;
  driver: string | null;
  battery: number | null;
  ac: boolean | null;
  cpuTemp: number | null;
  gpuTemp: number | null;
  cpuFan: number | null;
  gpuFan: number | null;
  mode: number | null;
  modeSupported: boolean;
  gpu: Gpu | null;
  gpuRestartPending: boolean;
  chargeLimit: number | null;
  chargeSupported: boolean;
  overdrive: boolean | null;
  keyboard: number | null;
  keyboardSupported: boolean;
  display: { hz: number; rates: number[] } | null;
  power: Power | null;
  autostart: boolean;
  autoHz: boolean;
  autoGpu: boolean;
  customFans: boolean;
  lighting: Lighting | null;
  powerCap: number | null;
  powerCapSupported: boolean;
  fnLock: boolean | null;
  micMuted: boolean | null;
  bios: string | null;
  biosDate: string | null;
  modelCode: string | null;
};
export type Lighting = { effect: number; color: number[]; speed: number };
export type Power = {
  rateMw: number | null;
  charging: boolean;
  remainingMwh: number | null;
  fullMwh: number | null;
  designMwh: number | null;
  cycles: number | null;
  health: number | null;
};
export type Service = {
  id: string;
  title: string;
  state: string;
  startMode: string;
  consequence: string;
  manageable: boolean;
  replaces: string | null;
};
export type HotkeyStatus = {
  listener: "starting" | "listening" | "working" | "unavailable";
  detail: string;
  shortcuts: { keys: string; action: string; ok: boolean }[];
};

export const native = isTauri();

// Browser preview only (npm run dev without Tauri). The UI labels it as preview data.
const preview: State = {
  model: "Preview laptop",
  driver: null,
  battery: 80,
  ac: true,
  cpuTemp: 62,
  gpuTemp: null,
  cpuFan: 2900,
  gpuFan: 3100,
  mode: 0,
  modeSupported: true,
  gpu: "standard",
  gpuRestartPending: false,
  chargeLimit: 80,
  chargeSupported: true,
  overdrive: false,
  keyboard: 2,
  keyboardSupported: true,
  display: { hz: 240, rates: [60, 240] },
  power: { rateMw: 0, charging: false, remainingMwh: 50600, fullMwh: 63300, designMwh: 90000, cycles: null, health: 70 },
  autostart: true,
  autoHz: false,
  autoGpu: false,
  customFans: false,
  lighting: { effect: 0, color: [255, 255, 255], speed: 1 },
  powerCap: null,
  powerCapSupported: true,
  fnLock: false,
  micMuted: false,
  bios: "GU604VI.313",
  biosDate: "08/13/2024",
  modelCode: "GU604VI",
};
const powerCaps: Record<number, number> = {};
const biosPackage = {
  id:"bios",category:"BIOS",title:"BIOS Update for Windows",version:"314",date:"2025/10/01",size:"16.06 MB",description:"Improves overall system responsiveness.",severity:"Recommended",checksum:"",
  installed:"GU604VI.313",device:"System BIOS",status:"available" as const,firmware:true,download:true,recommended:true,
};
const catalog:Report = {
  system:{model:"GU604VI",bios:"GU604VI.313",build:26100}, checked:Date.now()/1000-300, checking:false, error:null,preferences:{automatic:true,notify:true},
  packages:[biosPackage,{...biosPackage,id:"lan",category:"Networking",title:"Intel Wireless LAN",device:"Intel Wi-Fi 6E AX211",installed:"24.50.0.4",version:"V24.50.0.4",size:"25.42 MB",date:"2026/07/01",description:"Wireless LAN driver for AX211.",status:"current",firmware:false,recommended:false}]
};
const mockServices: Service[] = [
  { id: "ASUSOptimization", title: "Hotkeys and optimization", state: "Running", startMode: "Auto", consequence: "Handles the laptop's special keys alongside Armourless.", manageable: false, replaces: "M3, M4, Fn+F4, Fn+F5, the keyboard backlight keys and the screen brightness keys" },
  { id: "ASUSSystemAnalysis", title: "System analysis", state: "Running", startMode: "Auto", consequence: "Stops vendor usage reporting until restarted.", manageable: true, replaces: null },
];

// Factory curves read from a GU604VI, resampled to 30-100 °C.
const factory: Record<number, number[]> = { 0: [10, 13, 15, 18, 31, 54, 54, 54], 1: [18, 20, 23, 25, 46, 92, 92, 92], 2: [0, 0, 0, 0, 15, 31, 31, 31] };
const customCurves: Record<number, { cpu: number[]; gpu: number[] }> = {};

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (native) return invoke<T>(cmd, args);
  // Mimic slow hardware so the switching states can be previewed.
  const slow: Record<string, number> = { set_gpu: 2500, set_refresh: 1200, set_mode: 500, change_service: 2000 };
  await new Promise((r) => setTimeout(r, slow[cmd] ?? 150));
  switch (cmd) {
    case "set_hardware_preferences": catalog.preferences=args!.preferences as Report["preferences"];return structuredClone(catalog) as T;
    case "check_hardware_updates": catalog.checked=Date.now()/1000;return structuredClone(catalog) as T;
    case "hardware_updates": return structuredClone(catalog) as T;
    case "download_hardware_update": break;
    case "get_state":
      return { ...preview } as T;
    case "set_mode": preview.mode = args!.mode as number; preview.customFans = !!customCurves[preview.mode]; preview.powerCap = powerCaps[preview.mode] ?? null; break;
    case "set_charge_limit": preview.chargeLimit = args!.limit as number; break;
    case "set_overdrive": preview.overdrive = args!.on as boolean; break;
    case "set_keyboard": preview.keyboard = args!.level as number; break;
    case "set_refresh": preview.display!.hz = args!.hz as number; preview.autoHz = false; break;
    case "set_autostart": preview.autostart = args!.on as boolean; break;
    case "fan_curves": {
      const m = args!.mode as number;
      const fan = (k: "cpu" | "gpu") => ({ factory: factory[m], min: factory[2], custom: customCurves[m]?.[k] ?? null });
      return { mode: m, grid: [30, 40, 50, 60, 70, 80, 90, 100], cpu: fan("cpu"), gpu: fan("gpu") } as T;
    }
    case "set_fan_curve":
      customCurves[args!.mode as number] = { cpu: args!.cpu as number[], gpu: args!.gpu as number[] };
      preview.customFans = args!.mode === preview.mode;
      break;
    case "reset_fan_curve":
      delete customCurves[args!.mode as number];
      if (args!.mode === preview.mode) preview.customFans = false;
      break;
    case "set_power_cap": {
      const m = args!.mode as number, w = args!.watts as number | null;
      if (w == null) delete powerCaps[m]; else powerCaps[m] = w;
      if (m === preview.mode) preview.powerCap = w;
      break;
    }
    case "set_fn_lock": preview.fnLock = args!.on as boolean; break;
    case "set_mic_muted": preview.micMuted = args!.on as boolean; break;
    case "open_support": break;
    case "set_lighting": preview.lighting = args!.lighting as Lighting; break;
    case "set_auto_hz": preview.autoHz = args!.on as boolean; break;
    case "set_auto_gpu":
      preview.autoGpu = args!.on as boolean;
      if (preview.autoGpu && preview.gpu === "eco") preview.gpu = "standard";
      break;
    case "set_gpu": {
      const to = args!.mode as Gpu;
      const restart = to === "ultimate" || preview.gpu === "ultimate";
      preview.gpu = to;
      preview.autoGpu = false;
      preview.gpuRestartPending = restart;
      return restart as T;
    }
    case "list_services":
      return structuredClone(mockServices) as T;
    case "change_service": {
      const svc = mockServices.find((x) => x.id === args!.id)!;
      const a = args!.action as string;
      svc.state = a === "stop" || a === "replace" ? "Stopped" : "Running";
      if (a === "replace") svc.startMode = "Manual";
      if (a === "restore") svc.startMode = "Auto";
      return undefined as T;
    }
    case "hotkey_status":
      return {
        listener: "listening",
        detail: "",
        shortcuts: [
          { keys: "Ctrl+Shift+F12", action: "Show or hide the panel", ok: true },
          { keys: "Ctrl+Shift+F5", action: "Next fan mode", ok: true },
          { keys: "Ctrl+Shift+Alt+F13", action: "Switch refresh rate", ok: true },
        ],
      } as T;
  }
  return undefined as T;
}
