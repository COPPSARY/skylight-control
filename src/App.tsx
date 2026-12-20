import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow, LogicalSize, LogicalPosition } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { PanelLeftOpen, PanelLeftClose, X, Plug, Gauge, Cpu, Monitor, BatteryCharging, Keyboard, Leaf, Scale, Zap, Moon, Layers, Rocket, Sun, SunDim, type LucideIcon } from "lucide-react";
import { call, native, type Gpu, type State } from "./api";
import { Segmented, Toggle, type Option } from "./Segmented";
import { Details } from "./Details";
import { Logo } from "./Logo";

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
const gpus: Option<Gpu>[] = [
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

type Confirm = { title: string; body: string; action: string; run: () => Promise<void> };

export function App() {
  const [s, setS] = useState<State | null>(null);
  const [hint, setHint] = useState("");
  const [notice, setNotice] = useState<{ text: string; error?: boolean } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [expanded, setExpanded] = useState(false);
  const noticeTimer = useRef<number>(undefined);

  const refresh = useCallback(async () => {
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
    let un: (() => void) | undefined;
    if (native) listen("panel-open", refresh).then((f) => (un = f));
    return () => {
      clearInterval(id);
      document.removeEventListener("visibilitychange", vis);
      un?.();
    };
  }, [refresh]);

  /** Optimistic change: update the UI now, revert by refetching if the device refuses. */
  async function apply<K extends keyof State>(key: K, value: State[K], cmd: string, args: Record<string, unknown>, done?: string) {
    setS((p) => (p ? { ...p, [key]: value } : p));
    setBusy(key);
    try {
      await call(cmd, args);
      if (done) say(done);
    } catch (e) {
      say(String(e), true);
    } finally {
      setBusy(null);
      refresh();
    }
  }

  function chooseGpu(to: Gpu) {
    if (!s) return;
    const from = s.gpu;
    if (to === "eco" && from === "ultimate") {
      say("Switch to Standard and restart first, then choose Eco.", true);
      return;
    }
    const run = async () => {
      setBusy("gpu");
      try {
        const restart = await call<boolean>("set_gpu", { mode: to, confirmed: true });
        say(restart ? "Restart to finish switching the GPU." : "GPU mode changed.");
      } catch (e) {
        say(String(e), true);
      } finally {
        setBusy(null);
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

  async function toggleDetails() {
    const next = !expanded;
    if (native) {
      const w = getCurrentWindow();
      const scale = await w.scaleFactor();
      const pos = (await w.outerPosition()).toLogical(scale);
      const width = next ? PANEL_W + DETAILS_W : PANEL_W;
      // Grow to the left so the panel itself stays where the user put it.
      const dx = next ? -DETAILS_W : DETAILS_W;
      await w.setSize(new LogicalSize(width, PANEL_H));
      await w.setPosition(new LogicalPosition(Math.max(0, pos.x + dx), pos.y));
    }
    setExpanded(next);
  }

  const restartPending = s?.gpuRestartPending;
  const line = notice?.text || hint || (restartPending ? "Restart to finish switching the GPU." : "");

  return (
    <div className={`shell${expanded ? " expanded" : ""}`}>
      {expanded && s && <Details s={s} onConfirm={setConfirm} say={say} />}
      <section className="panel" aria-label="Armourless">
        <header data-tauri-drag-region>
          <Logo />
          <span className="title" data-tauri-drag-region>
            Armourless
          </span>
          {!native && <span className="badge">Preview data</span>}
          <span className="spacer" data-tauri-drag-region />
          <button className="icon" aria-label={expanded ? "Hide details" : "Show details"} title={expanded ? "Hide details" : "Show details"} onClick={toggleDetails}>
            {expanded ? <PanelLeftClose size={16} /> : <PanelLeftOpen size={16} />}
          </button>
          <button className="icon" aria-label="Hide panel" title="Hide (M4 or tray icon brings it back)" onClick={() => native && getCurrentWindow().hide()}>
            <X size={16} />
          </button>
        </header>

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
              <Stat label="CPU" value={s.cpuTemp} unit="°" />
              <Stat label="GPU" value={s.gpuTemp} unit="°" fallback={s.gpu === "eco" ? "Off" : "Idle"} />
              <Stat label="Fans" value={s.cpuFan != null ? Math.max(s.cpuFan, s.gpuFan ?? 0) : null} unit="" small="rpm" />
              <Stat label="Battery" value={s.battery} unit="%" icon={s.ac ? <Plug size={11} aria-label="Plugged in" /> : null} />
            </div>

            {s.modeSupported && (
              <Row label="Mode" icon={Gauge} color={modes.find((m) => m.value === s.mode)?.tint ?? C.gray}>
                <Segmented label="Performance mode" options={modes} value={s.mode} busy={busy === "mode"} onHint={setHint}
                  onChange={(v) => apply("mode", v, "set_mode", { mode: v })} />
              </Row>
            )}

            {s.gpu && (
              <Row label="GPU" icon={Cpu} color={gpus.find((g) => g.value === s.gpu)?.tint ?? C.gray}>
                <Segmented label="GPU mode" options={gpus} value={s.gpu} busy={busy === "gpu"} onHint={setHint} onChange={chooseGpu} />
              </Row>
            )}

            {s.display && s.display.rates.length > 1 && (
              <Row
                label="Screen"
                icon={Monitor}
                color={C.teal}
                extra={s.overdrive != null && (
                  <Toggle label="Overdrive" hint="Faster pixel response for less motion blur. Can add slight edge shimmer." on={s.overdrive} onHint={setHint}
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
                  busy={busy === "display"}
                  onHint={setHint}
                  onChange={(hz) => apply("display", { ...s.display!, hz }, "set_refresh", { hz })}
                />
              </Row>
            )}

            {s.chargeSupported && (
              <Row label="Charge limit" icon={BatteryCharging} color={C.green}>
                <Segmented label="Battery charge limit" options={limits} value={s.chargeLimit} busy={busy === "chargeLimit"} onHint={setHint}
                  onChange={(v) => apply("chargeLimit", v, "set_charge_limit", { limit: v })} />
              </Row>
            )}

            {s.keyboardSupported && (
              <Row label="Keyboard" icon={Keyboard} color={s.keyboard ? C.yellow : C.gray}>
                <Segmented label="Keyboard backlight" options={lights} value={s.keyboard} busy={busy === "keyboard"} onHint={setHint}
                  onChange={(v) => apply("keyboard", v, "set_keyboard", { level: v })} />
              </Row>
            )}
          </>
        )}

        <footer className={notice?.error ? "error" : restartPending && !hint && !notice ? "warn" : ""} aria-live="polite">
          <span>{line}</span>
          {restartPending && !hint && !notice && (
            <button className="link" onClick={() => setConfirm({
              title: "Restart now?",
              body: "Save your work first. Windows will restart immediately.",
              action: "Restart",
              run: async () => { await call("restart_pc", { confirmed: true }); },
            })}>Restart</button>
          )}
        </footer>

        {confirm && <Sheet c={confirm} close={() => setConfirm(null)} />}
      </section>
    </div>
  );
}

function Row({ label, icon: Icon, color, extra, children }: { label: string; icon: LucideIcon; color: string; extra?: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className="row">
      <div className="row-head">
        <span className="row-label">
          <span className="tile" style={{ background: color }} aria-hidden>
            <Icon size={12} strokeWidth={2.4} />
          </span>
          {label}
        </span>
        {extra}
      </div>
      {children}
    </div>
  );
}

function Stat({ label, value, unit, small, fallback = "—", icon }: { label: string; value: number | null; unit: string; small?: string; fallback?: string; icon?: React.ReactNode }) {
  return (
    <div className="stat">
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
          <button ref={cancel} className="btn" onClick={close}>Cancel</button>
          <button className="btn primary" onClick={() => { close(); c.run(); }}>{c.action}</button>
        </div>
      </div>
    </div>
  );
}
