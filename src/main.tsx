import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  Activity,
  ArrowDownLeft,
  ArrowUpRight,
  Battery,
  Check,
  ChevronRight,
  Cpu,
  Fan,
  Gauge,
  Keyboard,
  LayoutDashboard,
  Monitor,
  Moon,
  Pin,
  Settings,
  ShieldCheck,
  Sun,
  X,
  Zap,
  Minus,
  type LucideIcon,
} from "lucide-react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  getCurrentWindow,
  currentMonitor,
  LogicalSize,
  PhysicalPosition,
} from "@tauri-apps/api/window";
import logo from "../amourless.svg";
import "./style.css";
import "./liquid.css";
import "./workspace.css";
import { GlassFilters } from "./GlassFilters";
import { SystemTools } from "./SystemTools";
import { HotkeySettings } from "./HotkeySettings";
import { listen } from "@tauri-apps/api/event";

type Snapshot = {
  model: string;
  battery: number | null;
  ac: boolean | null;
  cpuTemp: number | null;
  gpuTemp: number | null;
  cpuFan: number | null;
  gpuFan: number | null;
  mode: number | null;
  chargeLimit: number | null;
  writable: boolean;
  reason: string;
};
const empty: Snapshot = {
  model: "Device not connected",
  battery: null,
  ac: null,
  cpuTemp: null,
  gpuTemp: null,
  cpuFan: null,
  gpuFan: null,
  mode: null,
  chargeLimit: null,
  writable: false,
  reason: "Open the desktop app to connect to your laptop.",
};
const pages = [
  { name: "Overview", icon: LayoutDashboard },
  { name: "Performance", icon: Gauge },
  { name: "Graphics & Display", icon: Monitor },
  { name: "Battery", icon: Battery },
  { name: "Lighting & Keys", icon: Keyboard },
  { name: "Settings", icon: Settings },
  { name: "Services", icon: ShieldCheck },
  { name: "Switch to Armourless", icon: ArrowUpRight },
];
function preference() {
  try {
    return localStorage.getItem("effects") === "reduced" ? "reduced" : "full";
  } catch {
    return "full";
  }
}
function IconButton({
  icon: Icon,
  label,
  onClick,
  active = false,
}: {
  icon: LucideIcon;
  label: string;
  onClick: () => void;
  active?: boolean;
}) {
  return (
    <button
      className={`icon-button ${active ? "active" : ""}`}
      title={label}
      aria-label={label}
      aria-pressed={active}
      onClick={onClick}
    >
      <Icon size={17} />
    </button>
  );
}
function App() {
  const [data, setData] = useState(empty),
    [page, setPage] = useState("Overview"),
    [compact, setCompact] = useState(false),
    [pinned, setPinned] = useState(false),
    [effects, setEffects] = useState(preference),
    [message, setMessage] = useState(""),
    [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<{
    kind: "mode" | "charge";
    value: number;
    title: string;
    reason: string;
  } | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen("panel-open", () => setCompact(true)).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
  useEffect(() => {
    if (!isTauri()) return;
    try {
      if (!localStorage.getItem("setup-reviewed")) {
        setPage("Switch to Armourless");
        localStorage.setItem("setup-reviewed", "1");
      }
    } catch {}
  }, []);
  async function refresh() {
    if (isTauri())
      try {
        setData(await invoke<Snapshot>("snapshot"));
      } catch (e) {
        setMessage(String(e));
      }
  }
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    let stopped = false;
    const poll = async () => {
      if (!document.hidden) await refresh();
      if (!stopped) timer = setTimeout(poll, 2000);
    };
    void poll();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, []);
  useEffect(() => {
    document.documentElement.dataset.theme = "dark";
    document.documentElement.dataset.effects = effects;
    try {
      localStorage.setItem("effects", effects);
    } catch {}
  }, [effects]);
  useEffect(() => {
    if (pending) dialog.current?.showModal();
    else dialog.current?.close();
  }, [pending]);
  async function switchView() {
    try {
      if (isTauri()) {
        const win = getCurrentWindow();
        await win.setSize(
          new LogicalSize(compact ? 1120 : 380, compact ? 760 : 620),
        );
        if (!compact) {
          const m = await currentMonitor();
          if (m)
            await win.setPosition(
              new PhysicalPosition(
                m.workArea.position.x +
                  m.workArea.size.width -
                  Math.round(396 * m.scaleFactor),
                m.workArea.position.y + Math.round(16 * m.scaleFactor),
              ),
            );
        }
      }
      setCompact(!compact);
    } catch (e) {
      setMessage(String(e));
    }
  }
  async function confirm() {
    if (!pending) return;
    setBusy(true);
    try {
      await invoke("apply_setting", {
        kind: pending.kind,
        value: pending.value,
        confirmed: true,
      });
      setPending(null);
      await refresh();
      setMessage("Change applied and verified.");
    } catch (e) {
      setMessage(String(e));
      setPending(null);
    } finally {
      setBusy(false);
    }
  }
  function modes() {
    return (
      <section className="card">
        <div className="section-label">
          <Gauge size={16} />
          <h2>Performance</h2>
          {compact ? (
            <span className="sensor-inline">
              CPU {data.cpuTemp ?? "\u2014"}?C / {data.cpuFan ?? "\u2014"} RPM
            </span>
          ) : (
            <span className="tag">Firmware presets</span>
          )}
        </div>
        <div className="segmented">
          {["Quiet", "Balanced", "Turbo"].map((name, i) => {
            const value = [2, 0, 1][i];
            const Icon = [Moon, Gauge, Zap][i];
            return (
              <button
                key={name}
                disabled={
                  !data.writable ||
                  data.mode === null ||
                  busy ||
                  (value === 1 && data.ac !== true)
                }
                aria-pressed={data.mode === value}
                title={
                  value === 1 && data.ac !== true
                    ? "Turbo requires AC power"
                    : `${name}: changes power use, heat and fan noise`
                }
                onClick={() =>
                  setPending({
                    kind: "mode",
                    value,
                    title: `Switch to ${name}?`,
                    reason:
                      "Experimental adapter: physical write validation is pending. This changes the firmware performance preset. Power consumption, temperature, and fan noise may change. Choose your previous preset to revert. Other control services may override this setting.",
                  })
                }
              >
                <Icon size={16} />
                {name}
                {data.mode === value && <Check size={13} />}
              </button>
            );
          })}
        </div>
        <p className="hint">
          {data.mode === null
            ? "Unavailable on this connection."
            : "Firmware cooling"}
        </p>
      </section>
    );
  }
  function battery() {
    return (
      <section className="card">
        <div className="section-label">
          <Battery size={16} />
          <h2>Battery</h2>
          <span className={compact ? "sensor-inline" : "tag"}>
            {data.battery === null
              ? "Unavailable"
              : `${data.battery}% / ${data.ac ? "AC" : "Battery"}`}
          </span>
        </div>
        <div className="setting-row">
          <div>
            <strong>Charge limit</strong>
          </div>
          <span className="big-number">
            {data.chargeLimit ?? "—"}
            <small>%</small>
          </span>
        </div>
        <div className="segmented">
          {[60, 80, 100].map((value) => (
            <button
              key={value}
              disabled={!data.writable || data.chargeLimit === null || busy}
              aria-pressed={data.chargeLimit === value}
              onClick={() =>
                setPending({
                  kind: "charge",
                  value,
                  title: `Set charge limit to ${value}%?`,
                  reason:
                    "Experimental adapter: physical write validation is pending. Charging will stop at this level. A lower limit reduces time away from a charger. This does not discharge the battery. Set the limit to 100% to restore full charging.",
                })
              }
            >
              {value}%
            </button>
          ))}
        </div>
        <p className="hint">
          {data.chargeLimit === null
            ? "Charge control awaits a supported firmware connection."
            : "The limit does not discharge your battery."}
        </p>
      </section>
    );
  }
  function unavailable(title: string, description: string, Icon: LucideIcon) {
    return (
      <section className="card unavailable">
        <Icon size={28} strokeWidth={1.3} />
        <h2>{title}</h2>
        <p>{description}</p>
        <span className="tag">Adapter not yet validated</span>
      </section>
    );
  }
  return (
    <div className={`app ${compact ? "compact" : ""}`}>
      <GlassFilters />
      <header className="titlebar">
        <div
          className="brand"
          onMouseDown={() => {
            if (isTauri())
              void getCurrentWindow()
                .startDragging()
                .catch((e) => setMessage(String(e)));
          }}
        >
          <img src={logo} alt="" />
          <span>Armourless</span>
          <span className="version">PREVIEW</span>
        </div>
        <div className="window-actions">
          <IconButton
            icon={compact ? ArrowUpRight : ArrowDownLeft}
            label={compact ? "Open dashboard" : "Open compact panel"}
            onClick={() => void switchView()}
          />
          <IconButton
            icon={Pin}
            label="Keep on top"
            active={pinned}
            onClick={() => {
              if (isTauri())
                void getCurrentWindow()
                  .setAlwaysOnTop(!pinned)
                  .then(() => setPinned(!pinned))
                  .catch((e) => setMessage(String(e)));
              else setPinned(!pinned);
            }}
          />
          <IconButton
            icon={Minus}
            label="Minimize"
            onClick={() => {
              if (isTauri()) void getCurrentWindow().minimize();
            }}
          />
          <IconButton
            icon={X}
            label="Hide to tray"
            onClick={() => {
              if (isTauri()) void getCurrentWindow().hide();
            }}
          />
        </div>
      </header>
      <div className="workspace">
        {!compact && (
          <aside>
            <div className="device">
              <Monitor size={38} strokeWidth={1} />
              <strong>
                {data.model === empty.model
                  ? "Your ASUS laptop"
                  : data.model.split("_")[0]}
              </strong>
              <span>
                {isTauri() ? "Local device connection" : "Browser preview"}
              </span>
            </div>
            <nav aria-label="Main navigation">
              {pages.map(({ name, icon: Icon }) => (
                <button
                  key={name}
                  className={page === name ? "selected" : ""}
                  aria-current={page === name ? "page" : undefined}
                  onClick={() => setPage(name)}
                  title={name}
                >
                  <Icon size={18} />
                  {name}
                </button>
              ))}
            </nav>
          </aside>
        )}
        <main key={compact ? "compact" : page}>
          {!compact && (
            <div className="page-heading">
              <div>
                <h1>{page}</h1>
                <p className="device-name" title={data.model}>
                  {data.model}
                </p>
              </div>
              <span className="connection">
                {isTauri() ? "Live device" : "Preview"}
              </span>
            </div>
          )}
          {compact && (
            <>
              <div className="quick-heading">
                <h1>Quick controls</h1>
                <span title={data.model}>
                  {data.model === empty.model
                    ? "No device"
                    : data.model.replace("ROG ", "").split("_")[0]}
                </span>
              </div>
              <div className="quick-controls">
                {modes()}
                <section className="quick-graphics">
                  <div className="section-label">
                    <Monitor size={16} />
                    <h2>Graphics</h2>
                    <span className="sensor-inline">
                      GPU {data.gpuTemp ?? "\u2014"}?C /{" "}
                      {data.gpuFan ?? "\u2014"} RPM
                    </span>
                  </div>
                  <div className="availability-row">
                    <span>Routing control unavailable</span>
                    <button
                      onClick={() => {
                        setPage("Graphics & Display");
                        void switchView();
                      }}
                    >
                      Details <ChevronRight size={14} />
                    </button>
                  </div>
                </section>
                {battery()}
              </div>
              <div className="quick-status" title={data.reason}>
                {data.mode === null || data.chargeLimit === null
                  ? "Limited controls - see dashboard"
                  : "Firmware connected"}
              </div>
            </>
          )}
          {!isTauri() && !compact && (
            <div className="notice">
              <ShieldCheck size={17} />
              <span>
                Browser preview · Hardware controls require the desktop app.
              </span>
            </div>
          )}
          {!compact && page === "Overview" && (
            <>
              <div className="metrics">
                {[
                  { label: "CPU", value: data.cpuTemp, unit: "°C", icon: Cpu },
                  {
                    label: "GPU",
                    value: data.gpuTemp,
                    unit: "°C",
                    icon: Monitor,
                  },
                  {
                    label: "Battery",
                    value: data.battery,
                    unit: "%",
                    icon: Battery,
                  },
                ].map(({ label, value, unit, icon: Icon }) => (
                  <section className="metric" key={label}>
                    <div>
                      <Icon size={16} />
                      {label}
                    </div>
                    <strong>
                      {value ?? "—"}
                      <small>{unit}</small>
                    </strong>
                    <span>
                      {value === null
                        ? "Not available"
                        : label === "Battery"
                          ? data.ac
                            ? "Plugged in"
                            : "On battery"
                          : "Current temperature"}
                    </span>
                  </section>
                ))}
              </div>
              <div className="control-grid">
                {modes()}
                {battery()}
                {!compact && (
                  <>
                    <section className="card">
                      <div className="section-label">
                        <Fan size={16} />
                        <h2>Cooling</h2>
                        <span className="tag">Automatic</span>
                      </div>
                      <div className="fan-row">
                        <span>
                          CPU fan
                          <strong>
                            {data.cpuFan ?? "—"} <small>RPM</small>
                          </strong>
                        </span>
                        <span>
                          GPU fan
                          <strong>
                            {data.gpuFan ?? "—"} <small>RPM</small>
                          </strong>
                        </span>
                      </div>
                      <p className="hint">
                        Your firmware handles cooling. Custom curves remain off.
                      </p>
                    </section>
                    <button
                      className="card discover"
                      onClick={() => setPage("Graphics & Display")}
                    >
                      <Monitor size={25} strokeWidth={1.3} />
                      <div>
                        <h2>Device compatibility</h2>
                        <p>Graphics and display support</p>
                      </div>
                      <ChevronRight size={18} />
                    </button>
                  </>
                )}
              </div>
            </>
          )}
          {!compact && page === "Performance" && (
            <div className="control-grid">
              {modes()}
              {unavailable(
                "Advanced tuning",
                "Custom fan curves and power limits need model-specific validation before they can be enabled.",
                Fan,
              )}
            </div>
          )}
          {!compact && page === "Battery" && (
            <div className="control-grid">
              {battery()}
              <section className="card">
                <div className="section-label">
                  <Activity size={16} />
                  <h2>Power source</h2>
                </div>
                <h3>
                  {data.ac === null
                    ? "Unavailable"
                    : data.ac
                      ? "Connected to AC power"
                      : "Running on battery"}
                </h3>
                <p className="hint">
                  Automatic switching is not enabled. No background rules change
                  your settings.
                </p>
              </section>
            </div>
          )}
          {!compact &&
            page === "Graphics & Display" &&
            unavailable(
              "Graphics & display",
              "GPU routing can interrupt displays and require a restart. Controls stay unavailable until the model adapter is validated.",
              Monitor,
            )}
          {!compact &&
            page === "Lighting & Keys" &&
            unavailable(
              "Make it yours",
              "Keyboard effects and hotkey support depend on the exact keyboard and firmware. No changes are made until that hardware is supported.",
              Keyboard,
            )}
          {!compact && page === "Services" && <SystemTools />}
          {!compact && page === "Switch to Armourless" && <SystemTools setup />}
          {!compact && page === "Lighting & Keys" && <HotkeySettings />}
          {!compact && page === "Settings" && (
            <div className="control-grid">
              <section className="card">
                <div className="section-label">
                  <Sun size={16} />
                  <h2>Liquid Glass</h2>
                </div>
                <p className="hint">
                  Dark, always. Clear refraction or simpler effects.
                </p>
                <div className="segmented">
                  {["full", "reduced"].map((value) => (
                    <button
                      key={value}
                      aria-pressed={effects === value}
                      onClick={() => setEffects(value)}
                    >
                      {value[0].toUpperCase() + value.slice(1)}
                    </button>
                  ))}
                </div>
              </section>
              <section className="card">
                <div className="section-label">
                  <ShieldCheck size={16} />
                  <h2>Consent, every time</h2>
                </div>
                <p className="hint">
                  Sensitive changes explain their consequences and require
                  confirmation. No remembered consent, automatic restarts, or
                  silent service changes.
                </p>
                <h3>Device connection</h3>
                <p className="hint">{data.reason}</p>
              </section>
            </div>
          )}
          {compact && (
            <button className="expand-link" onClick={() => void switchView()}>
              Open full dashboard <ArrowUpRight size={15} />
            </button>
          )}
        </main>
      </div>
      {message && (
        <div className="toast" role="status">
          <span>{message}</span>
          <IconButton
            icon={X}
            label="Dismiss message"
            onClick={() => setMessage("")}
          />
        </div>
      )}
      <dialog
        ref={dialog}
        onCancel={(e) => {
          if (busy) e.preventDefault();
          else setPending(null);
        }}
      >
        <ShieldCheck size={27} />
        <h2>{pending?.title}</h2>
        <p>{pending?.reason}</p>
        <p className="hint">The change is applied only after you confirm.</p>
        <div className="dialog-actions">
          <button disabled={busy} onClick={() => setPending(null)}>
            Cancel
          </button>
          <button
            className="primary"
            disabled={busy}
            onClick={() => void confirm()}
          >
            {busy ? "Applying…" : "Confirm change"}
          </button>
        </div>
      </dialog>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
