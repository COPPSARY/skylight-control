import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Check, Download, RefreshCw, ShieldCheck, Usb } from "lucide-react";
import { call, native } from "./api";
import { Tile } from "./WorkspaceControls";

type Missing = { name: string | null; hardware: string[] | null };
type Candidate = { id: string; revision: number; title: string; hardware: string; size: number; licensed: boolean };
const example = { name: "Example USB controller", hardware: ["USB preview device"] };

export function useDrivers() {
  const [missing, set] = useState<Missing[]>();
  const [error, fail] = useState("");
  const [candidates, found] = useState<Candidate[]>();
  const [busy, progress] = useState("");
  const [message, say] = useState("");
  const [installed, finish] = useState(false);
  const [restart, requestRestart] = useState(false);
  const [selected, select] = useState<Candidate>();
  const refresh = useCallback(async () => {
    try {
      const list = native ? await call<Missing[]>("missing_drivers") : installed ? [] : [example];
      set((prev) => (JSON.stringify(prev) === JSON.stringify(list) ? prev : list));
      fail("");
    } catch (e) {
      fail(String(e));
    }
  }, [installed]);
  useEffect(() => {
    void refresh();
    if (!native) return;
    const listener = listen("device-connection", () => void refresh());
    const timer = window.setInterval(() => {
      if (!document.hidden) void refresh();
    }, 60000);
    return () => {
      window.clearInterval(timer);
      void listener.then((off) => off());
    };
  }, [refresh]);
  useEffect(() => {
    found(undefined);
    select(undefined);
  }, [missing]);
  async function search() {
    progress("Searching Windows Update…");
    fail("");
    say("");
    select(undefined);
    try {
      const list = native
        ? await call<Candidate[]>("search_drivers")
        : [
            {
              id: "example",
              title: "Example USB driver",
              size: 3500000,
              hardware: example.hardware[0],
              licensed: true,
              revision: 1,
            },
          ];
      found(list);
      if (!list.length) say("No matching driver offered. Check Windows Update or the manufacturer’s support page.");
    } catch (e) {
      fail(String(e));
    } finally {
      progress("");
    }
  }
  async function install(c: Candidate) {
    progress("Checking, downloading and installing…");
    fail("");
    say("");
    select(undefined);
    try {
      const reboot = native && (await call<boolean>("install_driver", { id: c.id, revision: c.revision, confirmed: true }));
      requestRestart(!!reboot);
      say(
        native
          ? reboot
            ? "Driver installed. Restart Windows to finish."
            : "Windows installed the driver."
          : "Preview only · No driver installed",
      );
      finish(true);
      found(undefined);
      await refresh();
    } catch (e) {
      fail(String(e));
    } finally {
      progress("");
    }
  }
  return { missing, refresh, error, candidates, busy, message, selected, select, search, install, restart, fail };
}
export function DriverSetup({ drivers: d }: { drivers: ReturnType<typeof useDrivers> }) {
  const count = d.missing?.length ?? 0;
  const [confirmRestart, confirm] = useState(false);
  return (
    <section className="group">
      <h3>Windows drivers</h3>
      <div className="group-body driver-setup">
        <div className="item">
          <strong className="row-label">
            <Tile icon={count ? Usb : Check} tint={count ? "#ff9f0a" : "#30b959"} />
            {!d.missing
              ? "Checking devices…"
              : count
                ? count + " missing driver" + (count !== 1 ? "s" : "")
                : "No missing drivers detected"}
          </strong>
          <button className="icon" disabled={!!d.busy} aria-label="Rescan drivers" onClick={d.refresh}>
            <RefreshCw size={13} />
          </button>
        </div>
        {d.missing?.map((m, i) => (
          <div className="package" key={i}>
            <strong>{m.name || "Unknown device"}</strong>
            <div className="caption">{m.hardware?.[0] ?? "No hardware ID reported"} · Code 28</div>
          </div>
        ))}
        {count > 0 && (
          <div className="pkg-actions">
            <button className="btn small" disabled={!!d.busy} onClick={d.search}>
              <RefreshCw size={12} />
              Find drivers
            </button>
            {native ? (
              <button
                className="link"
                onClick={() => call("open_support", { page: "windows-update" }).catch((e) => d.fail(String(e)))}
              >
                Windows Update
              </button>
            ) : (
              <span className="caption">Preview data</span>
            )}
          </div>
        )}
        {d.candidates?.map((c) => (
          <div key={c.id} className="package">
            <strong>{c.title}</strong>
            <div className="caption">
              {c.hardware} · {(c.size / 1048576).toFixed(1)} MB
            </div>
            {!c.licensed ? (
              <p>Review this driver’s terms in Windows Update.</p>
            ) : d.selected === c ? (
              <>
                <p>
                  Install this driver through Windows Update? Windows may ask for administrator permission. You choose when
                  to restart.
                </p>
                <div className="pkg-actions">
                  <button className="btn small" onClick={() => d.select(undefined)}>
                    Cancel
                  </button>
                  <button className="btn small" onClick={() => d.install(c)}>
                    <ShieldCheck size={13} />
                    Confirm installation
                  </button>
                </div>
              </>
            ) : (
              <button className="btn small" disabled={!!d.busy} onClick={() => d.select(c)}>
                <Download size={12} />
                Download and install
              </button>
            )}
          </div>
        ))}
        {(d.busy || d.message || d.error) && (
          <p className={d.error ? "problem" : "caption"} aria-live="polite">
            {d.error || d.busy || d.message}
          </p>
        )}
        {d.restart &&
          (confirmRestart ? (
            <div className="package">
              Save your work before restarting.
              <div className="pkg-actions">
                <button className="btn small" onClick={() => confirm(false)}>
                  Later
                </button>
                <button
                  className="btn small"
                  onClick={() => call("restart_pc", { confirmed: true }).catch((e) => d.fail(String(e)))}
                >
                  Restart now
                </button>
              </div>
            </div>
          ) : (
            <button className="btn small" onClick={() => confirm(true)}>
              Restart Windows…
            </button>
          ))}
      </div>
    </section>
  );
}
