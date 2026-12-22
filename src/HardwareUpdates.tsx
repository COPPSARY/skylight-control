import { useDrivers, DriverSetup } from "./DriverSetup";
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Download, RefreshCw, Check, X, ChevronRight, Microchip, Bell, RefreshCcw, ArrowDownToLine } from "lucide-react";
import { Tile } from "./WorkspaceControls";
import { call, native } from "./api";
import { Toggle } from "./Segmented";

const labels = {
  available: "Update available",
  current: "Up to date",
  new: "New download",
  unknown: "Installed version unknown",
  incompatible: "Incompatible",
};
export type HardwarePackage = {
  id: string;
  title: string;
  version: string;
  category: string;
  date: string;
  size: string;
  description: string;
  severity: string;
  checksum: string;
  installed: string | null;
  device: string | null;
  status: keyof typeof labels;
  firmware: boolean;
  download: boolean;
  recommended: boolean;
};
type Preferences = { automatic: boolean; notify: boolean };
export type Report = {
  system: { model: string; bios: string | null; build: number } | null;
  checked: number | null;
  error: string | null;
  checking: boolean;
  preferences: Preferences;
  packages: HardwarePackage[];
};

export function useUpdates() {
  const [report, set] = useState<Report>();
  const [error, fail] = useState("");
  useEffect(() => {
    let alive = true;
    const receive = (data: Report) => {
      if (alive && data) {
        set(data);
        fail("");
      }
    };
    const refresh = () =>
      call<Report>("hardware_updates")
        .then(receive)
        .catch((e) => fail(String(e)));
    const sub = native ? listen<Report>("hardware-updates", (e) => receive(e.payload)) : null;
    if (sub) sub.then(refresh).catch((e) => fail(String(e)));
    else refresh();
    return () => {
      alive = false;
      sub?.then((off) => off());
    };
  }, []);
  const drivers = useDrivers();
  return { report, set, error, fail, drivers, count: report?.packages.filter((p) => p.recommended).length ?? 0 };
}

function lastCheck(seconds: number | null) {
  if (!seconds) return "No successful checks yet";
  const minutes = Math.max(0, Math.floor((Date.now() / 1000 - seconds) / 60));
  return (
    "Last checked " +
    (minutes === 0
      ? "just now"
      : minutes < 60
        ? `${minutes} min ago`
        : minutes < 1440
          ? `${Math.floor(minutes / 60)} h ago`
          : new Date(seconds * 1000).toLocaleString())
  );
}

export function HardwareUpdates({
  updates,
  close,
  model,
}: {
  updates: ReturnType<typeof useUpdates>;
  close: () => void;
  model: string;
}) {
  const { report: r, set, error, fail, count } = updates;
  const [tab, choose] = useState(0);
  const [busy, start] = useState("");
  const [message, say] = useState("");
  const [, tick] = useState(0);
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 60000);
    return () => clearInterval(t);
  }, []);
  const installed = new Set<string>();
  const items =
    r?.packages.filter((p) => {
      if (tab === 0) return p.recommended;
      if (tab === 2) return true;
      if (!p.installed || !p.device || installed.has(p.device)) return false;
      installed.add(p.device);
      return true;
    }) ?? [];
  async function run(command: string, args?: Record<string, unknown>) {
    if (busy) return;
    start(command);
    fail("");
    say("");
    try {
      if (command === "download_hardware_update") {
        const file = await call<string>(command, args);
        say(native ? "Saved to Downloads · " + file : "Preview only · No file downloaded");
      } else set(await call<Report>(command, args));
    } catch (e) {
      fail(String(e));
    } finally {
      start("");
    }
  }
  const checking = busy === "check_hardware_updates" || r?.checking;
  return (
    <aside className="details workspace" aria-label="ASUS updates">
      <div className="workspace-head" data-tauri-drag-region>
        <Tile icon={ArrowDownToLine} tint="#0a84ff" />
        <strong>Updates</strong>
        <span className="spacer" />
        <button
          className="btn small"
          disabled={!!busy || checking}
          onClick={() => {
            void updates.drivers.refresh();
            void run("check_hardware_updates");
          }}
        >
          <RefreshCw className={checking ? "rotate" : ""} size={13} />
          {checking ? "Checking…" : "Check now"}
        </button>
        <button className="icon" aria-label="Close updates" onClick={close}>
          <X size={16} />
        </button>
      </div>
      <div className="details-scroll">
        <strong>
          {model}
          {r?.system && !model.includes(r.system.model) && " · " + r.system.model}
        </strong>
        <p className="caption">
          {r?.system && `Windows ${r.system.build >= 22000 ? "11" : "10"} (${r.system.build}) · `}
          {lastCheck(r?.checked ?? null)}
        </p>
        {(error || r?.error) && (
          <p className="problem" role="alert">
            {error || r?.error} {r?.error && r.checked ? "Showing the last successful check." : ""}
          </p>
        )}
        {(message || busy === "download_hardware_update") && (
          <p role="status" className="result">
            {message || "Downloading from ASUS…"}
          </p>
        )}
        <div className="workspace-tabs" role="group" aria-label="View updates">
          {[`Available (${count})`, "Installed", "All downloads"].map((t, i) => (
            <button key={i} aria-pressed={tab === i} onClick={() => choose(i)}>
              {t}
            </button>
          ))}
        </div>
        {items.length === 0 && (
          <div className="no-items">
            {checking ? (
              "Checking ASUS support…"
            ) : !r?.checked ? (
              "Check now to load the ASUS catalog."
            ) : tab === 0 ? (
              <>
                <Check size={18} />
                No confirmed updates
              </>
            ) : (
              "No matching packages"
            )}
          </div>
        )}
        {tab === 1 && <p className="caption">Installed versions matched to the ASUS catalog</p>}
        {[true, false].map((fw) => {
          const rows = items.filter((p) => p.firmware === fw);
          return (
            rows.length > 0 && (
              <section key={String(fw)} className="group">
                <h3>{fw ? "BIOS & firmware" : "Drivers & utilities"}</h3>
                <div className="group-body">
                  {rows.map((p) => (
                    <article key={p.id} className="package">
                      <strong className="row-label">
                        <Tile icon={fw ? Microchip : Download} tint={fw ? "#5e5ce6" : "#32ade6"} />
                        {tab === 1 ? p.device : p.title}
                      </strong>
                      <div className="caption">
                        {p.installed && "Installed " + p.installed}
                        {tab !== 1 && (p.installed ? " · ASUS " : "ASUS ")}
                        {tab !== 1 && p.version}
                      </div>
                      {tab !== 1 && (
                        <>
                          <div className="pkg-actions">
                            <span className={p.recommended ? "result" : "caption"}>{labels[p.status]}</span>
                            {p.download && (
                              <button
                                className="btn small"
                                title="Save to Downloads"
                                disabled={!!busy}
                                onClick={() => run("download_hardware_update", { id: p.id })}
                              >
                                <Download size={13} />
                                Download
                              </button>
                            )}
                          </div>
                          <details>
                            <summary>
                              <ChevronRight size={12} />
                              Release notes{p.size && " · " + p.size}
                            </summary>
                            <p>{[p.category, p.date, p.severity].filter(Boolean).join(" · ")}</p>
                            <p>{p.description}</p>
                            {p.checksum && <p>SHA-256 {p.checksum}</p>}
                          </details>
                        </>
                      )}
                    </article>
                  ))}
                </div>
              </section>
            )
          );
        })}
        <DriverSetup drivers={updates.drivers} />
        {r && (
          <section className="group">
            <h3>Preferences</h3>
            <div className="group-body">
              {(["automatic", "notify"] as const).map((k) => (
                <div key={k} className="item">
                  <Tile icon={k === "automatic" ? RefreshCcw : Bell} tint={k === "automatic" ? "#30b779" : "#ff9f0a"} />
                  <Toggle
                    label={k === "automatic" ? "Check automatically every 24 hours" : "Notify about new updates"}
                    hint=""
                    onHint={() => {}}
                    on={r.preferences[k]}
                    onChange={(on) => run("set_hardware_preferences", { preferences: { ...r.preferences, [k]: on } })}
                  />
                </div>
              ))}
              <p className="caption">
                Only your model and Windows edition are sent to ASUS. ASUS downloads are saved without installing.
              </p>
            </div>
          </section>
        )}
      </div>
    </aside>
  );
}
