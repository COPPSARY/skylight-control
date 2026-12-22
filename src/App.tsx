import { useCallback, useEffect, useRef, useState } from "react";
import { currentMonitor, getCurrentWindow, LogicalSize, LogicalPosition } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { PanelLeftOpen, PanelLeftClose, X, Plug, Fan, Cpu, Monitor, BatteryCharging, Keyboard, Leaf, Scale, Zap, Moon, Layers, Rocket, Sun, SunDim, type LucideIcon } from "lucide-react";
import { call, native, type Gpu, type State } from "./api";
import { Segmented, Toggle, type Option } from "./Segmented";
import { Details } from "./Details";
import { LightingSheet, LightingSwatch } from "./Lighting";
import { replaceConfirm } from "./conflicts";
import type { Service } from "./api";
import { Logo } from "./Logo";
import { HardwareUpdates, useUpdates } from "./HardwareUpdates";
import { Download, ChevronLeft, Mouse } from "lucide-react";
import { useDevices } from "./devices";
import { Devices } from "./DevicesPane";
import { Tile } from "./WorkspaceControls";

const PANEL_W = 340;
const DETAILS_W = 360;
const PANEL_H = 500;

// Apple system colours (dark). Used as solid tints only, never as pastel fills.
const C = { blue: "#0a84ff", indigo: "#5e5ce6", orange: "#ff9f0a", green: "#30d158", purple: "#bf5af2", gray: "#636366", teal: "#40c8e0", yellow: "#ffd60a" };

const modes: Option<number>[] = [
  { value: 2, label: "Silent", icon: Moon, tint: C.blue, hint: "Quiet fans and lower power. Good for browsing and battery." },
  { value: 0, label: "Balanced", icon: Scale, tint: C.indigo, hint: "Default power and fan behaviour for everyday use." },
  { value: 1, label: "Turbo", icon: Zap, tint: C.orange, hint: "Maximum CPU and GPU power with louder fans. Best plugged in." },
];
type GpuChoice = Gpu;
const gpus: Option<GpuChoice>[] = [
  { value: "eco", label: "Eco", icon: Leaf, tint: C.green, hint: "Turns the discrete GPU off. Longest battery life." },
  { value: "standard", label: "Standard", icon: Layers, tint: C.blue, hint: "Discrete GPU wakes only when an app needs it." },
  { value: "ultimate", label: "Ultimate", icon: Rocket, tint: C.purple, hint: "Screen runs directly on the discrete GPU for lowest latency. Needs a restart." },
];
const limits: Option<number>[] = [60, 80, 100].map((v) => ({
  value: v,
  label: `${v}%`,
  hint: v === 100 ? "Charge fully. Use before a day away from a charger." : `Stop charging at ${v}% to slow battery wear.`,
}));
const lights: Option<number>[] = [
  { value: 0, label: "Off", hint: "Keyboard backlight off." },
  { value: 1, label: "Low", icon: SunDim, hint: "Dim keyboard backlight." },
  { value: 2, label: "Mid", hint: "Medium keyboard backlight." },
  { value: 3, label: "High", icon: Sun, hint: "Brightest keyboard backlight." },
];

type Confirm = { title: string; body: string; action: string; cancel?: string; run: () => Promise<void> };

export function App() {
  const [s, setS] = useState<State | null>(null);
  const [hint, setHint] = useState("");
  const [notice, setNotice] = useState<{ text: string; error?: boolean } | null>(null);
  // A change in flight: which row, the value it is switching to, and what to tell the user meanwhile.
  const [pending, setPendingState] = useState<{ key: string; target: unknown; text: string } | null>(null);
  const pendingRef = useRef(false);
  const setPending = (p: typeof pending) => {
    pendingRef.current = !!p;
    setPendingState(p);
  };
  const target = <T,>(key: string) => (pending?.key === key ? (pending.target as T) : undefined);
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [update, setUpdate] = useState<string | null>(null);
  useEffect(() => {
    if (!native) return;
    let active = true;
    const check = () => {
      if (document.hidden) return;
      call<string | null>("check_update").then(version => {
        if (active) setUpdate(version);
      }).catch(() => {}); // Offline checks should not interrupt hardware controls.
    };
    check();
    const timer = window.setInterval(check, 15 * 60 * 1000);
    document.addEventListener("visibilitychange", check);
    return () => {
      active = false;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", check);
    };
  }, []);
  const updates = useUpdates();
  const accessories=useDevices();
  const [pane, setPane] = useState<"details"|"updates"|"devices"|null>(null);
  const expanded = pane !== null;
  const [lighting, setLighting] = useState(false);
  const noticeTimer = useRef<number>(undefined);
  const chooseGpuRef = useRef<(g: GpuChoice) => void>(() => {});

  const refresh = useCallback(async () => {
    // Never let a poll overwrite the row while a switch is still running.
    if (pendingRef.current) return;
    try {
      setS(await call<State>("get_state"));
    } catch (e) {
      say(String(e), true);
    }
  }, []);

  function say(text: string, error = false) {
    setNotice({ text, error });
    clearTimeout(noticeTimer.current);
    noticeTimer.current = window.setTimeout(() => setNotice(null), error ? 6000 : 2500);
  }

  // Poll while the panel is on screen; stop when hidden to stay light.
  useEffect(() => {
    refresh();
    const id = setInterval(() => document.visibilityState === "visible" && refresh(), 2000);
    const vis = () => document.visibilityState === "visible" && refresh();
    document.addEventListener("visibilitychange", vis);
    const subs = native
      ? [
          listen("panel-open", refresh),
          // A hotkey changed something while the panel was open.
          listen("state-changed", refresh),
          // GPU hotkeys route through the panel so the usual confirmation appears.
          listen<Gpu>("gpu-request", (e) => chooseGpuRef.current(e.payload)),
          // Auto GPU on unplug: turning the GPU off can close apps, so it asks every time.
          listen("gpu-auto-eco", () =>
            setConfirm({
              title: "On battery: turn off the discrete GPU?",
              body: "Auto GPU switches to Eco to save battery. Apps using the discrete GPU may close or stop responding, so save your work first.",
              action: "Switch to Eco",
              cancel: "Keep it on",
              run: async () => {
                setPending({ key: "gpu", target: "eco", text: "Turning off the discrete GPU… up to 20 s" });
                try {
                  await call("set_auto_gpu", { on: true, confirmed: true });
                } catch (e) {
                  say(String(e), true);
                } finally {
                  setPending(null);
                  refresh();
                }
              },
            }),
          ),
        ]
      : [];
    // Listeners are in place: collect anything sent while the panel was loading.
    if (native) Promise.all(subs).then(() => call("panel_ready"));
    return () => {
      clearInterval(id);
      document.removeEventListener("visibilitychange", vis);
      subs.forEach((p) => p.then((f) => f()));
    };
  }, [refresh]);

  /** Runs a device change, showing the switching state until the device answers. */
  async function apply(key: string, value: unknown, cmd: string, args: Record<string, unknown>, text = "") {
    setPending({ key, target: value, text });
    try {
      await call(cmd, args);
    } catch (e) {
      say(String(e), true);
    } finally {
      setPending(null);
      refresh();
    }
  }

  chooseGpuRef.current = chooseGpu;
  function chooseGpu(to: GpuChoice) {
    if (!s) return;
    const from = s.gpu;
    if (to === "eco" && from === "ultimate") {
      say("Switch to Standard and restart first, then choose Eco.", true);
      return;
    }
    const text =
      to === "eco" ? "Turning off the discrete GPU… up to 20 s"
      : from === "eco" ? "Turning on the discrete GPU… up to 20 s"
      : "Preparing the GPU switch…";
    const run = async () => {
      setPending({ key: "gpu", target: to, text });
      try {
        const restart = await call<boolean>("set_gpu", { mode: to, confirmed: true });
        say(restart ? "Restart to finish switching the GPU." : "GPU mode changed.");
      } catch (e) {
        say(String(e), true);
      } finally {
        setPending(null);
        refresh();
      }
    };
    if (to === "standard" && from === "eco") return void run();
    if (to === "eco")
      return setConfirm({
        title: "Turn off the discrete GPU?",
        body: "Apps using it (games, editors, some browsers) may close or stop responding, so save your work first. Displays connected through the GPU's ports will go blank.",
        action: "Switch to Eco",
        run,
      });
    if (to === "ultimate")
      return setConfirm({
        title: "Switch to Ultimate?",
        body: "The built-in screen will run directly on the discrete GPU after a restart. Battery life will be shorter and Eco is unavailable until you switch back. If BitLocker is on, Windows may ask for your recovery key after the restart. Have it ready.",
        action: "Switch",
        run,
      });
    return setConfirm({
      title: "Leave Ultimate mode?",
      body: "The GPU returns to Standard after a restart. If BitLocker is on, Windows may ask for your recovery key. Have it ready.",
      action: "Switch",
      run,
    });
  }

  async function showPane(next: typeof pane) {
    if (native) {
      const w = getCurrentWindow();
      const scale = await w.scaleFactor();
      const pos = (await w.outerPosition()).toLogical(scale);
      const screen=await currentMonitor();
      const area=screen?.workArea;
      const left=(area?.position.x??0)/scale;
      const available=area?area.size.width/scale:1100;
      const width = Math.min(available,PANEL_W + (next==="devices"?660:next==="updates"?410:next?DETAILS_W:0));
      // Grow to the left so the panel itself stays where the user put it.
      const dx = (await w.outerSize()).width/scale-width;
      await w.setSize(new LogicalSize(width, PANEL_H));
      await w.setPosition(new LogicalPosition(Math.max(left, Math.min(left+available-width,pos.x + dx)), pos.y));
    }
    setPane(next);
  }

  const restartPending = s?.gpuRestartPending;
  const working = pending?.text;
  const line = working || notice?.text || hint || (restartPending ? "Restart to finish switching the GPU." : "");

  return (
    <div className={`shell${expanded ? " expanded" : ""}`}>
      {pane==="details" && s && <Details s={s} onConfirm={setConfirm} say={say} onHint={setHint} refresh={refresh} onPending={setPending} />}
      {pane==="updates" && <HardwareUpdates updates={updates} model={s?.model??"ASUS"} close={()=>showPane(null)} />}
      {pane==="devices" && <Devices manager={accessories} close={()=>showPane(null)} />}
      <section className="panel" aria-label="Armourless">
        <header data-tauri-drag-region>
          <Logo />
          <span className="title" data-tauri-drag-region>
            Armourless
          </span>
          {!native && <span className="badge">Preview data</span>}
          <span className="spacer" data-tauri-drag-region />
          {update && <button className="link" disabled={!!pending || !!restartPending}
            title={restartPending ? "Restart Windows to finish the GPU change first." : `Update to v${update}`}
            onClick={() => setConfirm({
              title: `Update to v${update}?`,
              body: "Armourless will download and verify the update, then restart automatically. Windows will stay open.",
              action: "Update and restart",
              run: async () => {
                setPending({ key: "update", target: update, text: "Downloading and verifying update…" });
                try {
                  await call("install_update", { version: update });
                } catch (error) {
                  say(String(error), true);
                } finally {
                  setPending(null);
                }
              },
            })}>{pending?.key === "update" ? "Updating…" : "Update"}</button>}
          <button className="icon" aria-label={expanded ? "Hide details" : "Show details"} title={expanded ? "Hide details" : "Show details"} onClick={()=>showPane(expanded?null:"details")}>
            {expanded ? <PanelLeftClose size={16} /> : <PanelLeftOpen size={16} />}
          </button>
          <button className="icon" aria-label="Hide panel" title="Hide (M4 or tray icon brings it back)" onClick={() => native && call("hide_panel")}>
            <X size={16} />
          </button>
        </header>

        <div className="panel-body">
        {!s ? (
          <div className="loading">Connecting…</div>
        ) : s.driver ? (
          <div className="empty">
            <strong>Can't reach the laptop's firmware</strong>
            <p>{s.driver}</p>
          </div>
        ) : (
          <>
            <div className="stats" aria-label="Sensors">
              <Stat label="CPU" value={s.cpuTemp} unit="°" level={heat(s.cpuTemp)} />
              <Stat label="GPU" value={s.gpuTemp} unit="°" level={heat(s.gpuTemp)} fallback={s.gpu === "eco" ? "Off" : "Idle"} />
              <Stat label="Fans" value={s.cpuFan != null ? Math.max(s.cpuFan, s.gpuFan ?? 0) : null} unit="" small="rpm" />
              <PowerStat s={s} />
            </div>

            {s.modeSupported && (
              <Row label="Fan" icon={Fan} color={modes.find((m) => m.value === s.mode)?.tint ?? C.gray} tag={[s.customFans && "Custom fans", s.powerCap && `${s.powerCap} W cap`].filter(Boolean).join(" · ") || undefined}
                extra={s.ac != null && <span className="row-note" title="Each power source remembers its own mode">{s.ac ? "Plugged in" : "On battery"}</span>}>
                <Segmented label="Fan mode" options={modes} value={s.mode} pending={target<number>("mode")} onHint={setHint}
                  onChange={(v) => apply("mode", v, "set_mode", { mode: v }, `Applying ${modes.find((m) => m.value === v)!.label}…`)} />
              </Row>
            )}

            {s.gpu && (
              <Row label="GPU" icon={Cpu} color={gpus.find((g) => g.value === s.gpu)?.tint ?? C.gray}
                auto={s.autoGpu}>
                <Segmented label="GPU mode" options={gpus} value={s.gpu} pending={target<GpuChoice>("gpu")} onHint={setHint} onChange={chooseGpu} />
              </Row>
            )}

            {s.display && s.display.rates.length > 1 && (
              <Row
                label="Screen"
                auto={s.autoHz}
                icon={Monitor}
                color={C.teal}
                extra={s.overdrive != null && (
                  <Toggle label="Overdrive" hint="Speeds up pixel changes to reduce blur in games. Turn off if moving edges leave bright trails." on={s.overdrive} onHint={setHint}
                    onChange={(v) => apply("overdrive", v, "set_overdrive", { on: v })} />
                )}
              >
                <Segmented
                  label="Refresh rate"
                  options={s.display.rates.map((hz) => ({
                    value: hz,
                    label: `${hz} Hz`,
                    hint: hz === Math.min(...s.display!.rates) ? `${hz} Hz saves battery.` : `${hz} Hz makes motion smoother and uses more power.`,
                  }))}
                  value={s.display.hz}
                  pending={target<number>("display")}
                  onHint={setHint}
                  onChange={(hz) => apply("display", hz, "set_refresh", { hz }, "Changing refresh rate… screen may blink")}
                />
              </Row>
            )}

            {s.chargeSupported && (
              <Row label="Charge limit" icon={BatteryCharging} color={C.green} extra={<BatteryNow s={s} />}>
                <Segmented label="Battery charge limit" options={limits} value={s.chargeLimit} pending={target<number>("charge")} onHint={setHint}
                  onChange={(v) => apply("charge", v, "set_charge_limit", { limit: v })} />
              </Row>
            )}

            {s.keyboardSupported && (
              <Row label="Keyboard" icon={Keyboard} color={s.keyboard ? C.yellow : C.gray}
                extra={<LightingSwatch l={s.lighting} onClick={() => setLighting(true)} onHint={setHint} />}>
                <Segmented label="Keyboard backlight" options={lights} value={s.keyboard} pending={target<number>("keyboard")} onHint={setHint}
                  onChange={(v) => apply("keyboard", v, "set_keyboard", { level: v })} />
              </Row>
            )}
          </>
        )}

        </div>
        <nav className="shortcuts" aria-label="Hardware">
          <button aria-pressed={pane==="devices"} onClick={()=>showPane(pane==="devices"?null:"devices")}>
            <Tile icon={Mouse} tint="#5e5ce6"/>My devices{accessories.count>0&&<span className="device-count">{accessories.count}</span>}<ChevronLeft size={12}/>
          </button>
          <button aria-pressed={pane==="updates"} onClick={()=>showPane(pane==="updates"?null:"updates")}><Tile icon={Download} tint="#0a84ff"/>Updates{updates.count>0&&<span className="counter">{updates.count}</span>}<ChevronLeft size={12}/></button>
        </nav>
        <footer className={working ? "working" : notice?.error ? "error" : restartPending && !hint && !notice ? "warn" : ""} aria-live="polite">
          {working && <span className="spinner" aria-hidden />}
          <span>{line}</span>
          {restartPending && !working && (
            <button className="link" onClick={() => setConfirm({
              title: "Restart now?",
              body: "Save your work first. Windows will restart immediately.",
              action: "Restart",
              run: async () => { await call("restart_pc", { confirmed: true }); },
            })}>Restart</button>
          )}
        </footer>

        {confirm && <Sheet c={confirm} close={() => setConfirm(null)} />}
        {lighting && s && <LightingSheet value={s.lighting} close={() => setLighting(false)} say={say} refresh={refresh} onHint={setHint} />}
      </section>
    </div>
  );
}

function Row({ label, icon: Icon, color, auto, tag, extra, children }: { label: string; icon: LucideIcon; color: string; auto?: boolean; tag?: string; extra?: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className="row">
      <div className="row-head">
        <span className="row-label">
          <span className="tile" style={{ background: color }} aria-hidden>
            <Icon size={12} strokeWidth={2.4} />
          </span>
          {label}
          {auto && <span className="auto-tag" title="Changes automatically when you plug in or unplug. Pick a value to take over.">Auto</span>}
          {tag && <span className="auto-tag" title="Edit or reset in the details pane">{tag}</span>}
        </span>
        {extra}
      </div>
      {children}
    </div>
  );
}

type BatteryLook = "charging" | "hold" | "low" | "battery";

/** Battery state: colour and glyph come from this, so it reads without the text. */
function batteryState(s: State): [BatteryLook, string] {
  const p = s.power;
  const level = s.battery ?? 0;
  if (p?.charging) return ["charging", "Charging"];
  if (s.ac) {
    if (level >= 99) return ["hold", "Fully charged"];
    if (s.chargeLimit != null && level >= s.chargeLimit - 2) return ["hold", `On hold at ${s.chargeLimit}%`];
    return ["hold", "Plugged in, not charging"];
  }
  let text = "On battery";
  if (p?.rateMw && p.rateMw < 0 && p.remainingMwh) {
    const mins = Math.round((p.remainingMwh / -p.rateMw) * 60);
    text = `${Math.floor(mins / 60)}h ${String(mins % 60).padStart(2, "0")}m left`;
  }
  return [level <= 20 ? "low" : "battery", text];
}

function BatteryNow({ s }: { s: State }) {
  if (s.battery == null) return null;
  const [look, text] = batteryState(s);
  return (
    <span className={`battery-now ${look}`}>
      <span className="cell" aria-hidden>
        <span className="fill" style={{ width: `${Math.max(s.battery, 8)}%` }} />
        {look === "charging" && <Zap className="glyph" size={9} strokeWidth={0} fill="currentColor" />}
        {look === "hold" && <Plug className="glyph" size={9} strokeWidth={2.6} />}
      </span>
      <strong>{s.battery}%</strong>
      <span className="state">· {text}</span>
    </span>
  );
}

/** Live power flow: + while charging, − while discharging. */
function PowerStat({ s }: { s: State }) {
  const mw = s.power?.rateMw;
  const w = mw ? Math.round(Math.abs(mw) / 1000) : 0;
  return (
    <div className="stat">
      <span className="stat-value">
        {mw == null ? <span className="dim">—</span> : w === 0 ? <><Plug size={13} />AC</> : <>{mw > 0 ? "+" : "−"}{w}<small> W</small></>}
      </span>
      <span className="stat-label">Power</span>
    </div>
  );
}

const heat = (t: number | null) => (t == null ? undefined : t >= 95 ? "hot" : t >= 85 ? "warm" : undefined);

function Stat({ label, value, unit, small, fallback = "—", icon, level }: { label: string; value: number | null; unit: string; small?: string; fallback?: string; icon?: React.ReactNode; level?: string }) {
  return (
    <div className={`stat${level ? " " + level : ""}`}>
      <span className="stat-value">
        {value != null ? <>{value.toLocaleString()}{unit}{small && <small> {small}</small>}</> : <span className="dim">{fallback}</span>}
        {icon}
      </span>
      <span className="stat-label">{label}</span>
    </div>
  );
}

function Sheet({ c, close }: { c: Confirm; close: () => void }) {
  const cancel = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    cancel.current?.focus();
    const esc = (e: KeyboardEvent) => e.key === "Escape" && close();
    addEventListener("keydown", esc);
    return () => removeEventListener("keydown", esc);
  }, [close]);
  return (
    <div className="scrim" onClick={close}>
      <div className="sheet" role="alertdialog" aria-modal aria-labelledby="sheet-title" onClick={(e) => e.stopPropagation()}>
        <h2 id="sheet-title">{c.title}</h2>
        <p>{c.body}</p>
        <div className="sheet-actions">
          <button ref={cancel} className="btn" onClick={close}>{c.cancel ?? "Cancel"}</button>
          <button className="btn primary" onClick={() => { close(); c.run(); }}>{c.action}</button>
        </div>
      </div>
    </div>
  );
}
