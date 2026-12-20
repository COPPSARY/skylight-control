import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { RefreshCw, ShieldCheck } from "lucide-react";
type Service = {
  id: string;
  title: string;
  state: string;
  startMode: string;
  consequence: string;
  manageable: boolean;
};

export function SystemTools({ setup = false }: { setup?: boolean }) {
  const [services, setServices] = useState<Service[]>([]),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false),
    [loaded, setLoaded] = useState(false),
    [saved, setSaved] = useState("");
  const [pending, setPending] = useState<{
    service: Service;
    action: "start" | "stop";
  } | null>(null);
  const [saveConsent, setSaveConsent] = useState(false);
  const dialog = useRef<HTMLDialogElement>(null);
  async function refresh() {
    if (!isTauri()) {
      setLoaded(true);
      return;
    }
    setBusy(true);
    try {
      setServices(await invoke<Service[]>("list_services"));
      setError("");
      setLoaded(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    void refresh();
  }, []);
  useEffect(() => {
    if (pending || saveConsent) dialog.current?.showModal();
    else dialog.current?.close();
  }, [pending, saveConsent]);
  async function act() {
    setBusy(true);
    try {
      if (pending) {
        await invoke("change_service", {
          id: pending.service.id,
          action: pending.action,
          confirmed: true,
        });
        setPending(null);
        await refresh();
      } else {
        setSaved(
          await invoke<string>("migration_snapshot", { confirmed: true }),
        );
        setSaveConsent(false);
      }
    } catch (e) {
      setError(String(e));
      setPending(null);
      setSaveConsent(false);
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="system-tools">
      {setup ? (
        <>
          <section className="card">
            <div className="section-label">
              <ShieldCheck size={18} />
              <h2>Make room for Armourless?</h2>
            </div>
            <p>
              Review your current setup before switching. Keeping your existing
              software is always an option.
            </p>
            <p className="hint">
              Armourless can save readable device settings and current service
              states. A complete transfer of custom curves, game profiles,
              lighting and macros is not available. Unreadable values are never
              guessed.
            </p>
            <div className="notice">
              Replacement is blocked in this preview: essential device controls
              and a complete settings importer are not validated. Nothing will
              be uninstalled, stopped or overwritten.
            </div>
            <button
              className="tool-action"
              disabled={busy || !isTauri()}
              onClick={() => setSaveConsent(true)}
            >
              Save current device snapshot
            </button>
            {saved && (
              <p role="status" className="hint">
                Snapshot saved locally: {saved}. This is a backup of readable
                state, not a complete profile import.
              </p>
            )}
          </section>
          <section className="card">
            <h2>Not transferable yet</h2>
            <ul>
              <li>Custom fan curves and advanced power profiles</li>
              <li>Per-game scenarios and macros</li>
              <li>Keyboard and decorative lighting effects</li>
              <li>Any firmware setting that cannot be read</li>
            </ul>
            <p className="hint">
              Keep the current control software until these gaps are resolved.
              Downloading Armourless alone cannot start a migration; setup runs
              when the Windows app first opens.
            </p>
          </section>
        </>
      ) : (
        <section className="card">
          <div className="section-label">
            <ShieldCheck size={18} />
            <h2>ASUS services</h2>
            <button
              className="icon-button"
              aria-label="Refresh services"
              onClick={() => void refresh()}
              disabled={busy}
            >
              <RefreshCw size={16} />
            </button>
          </div>
          <p>
            Review each service before stopping it. Some support hotkeys, input
            or vendor features.
          </p>
          <p className="hint">
            Start and Stop require confirmation and Windows administrator
            approval. Startup types are preserved. There is no Stop all action.
          </p>
        </section>
      )}
      {error && (
        <div className="notice" role="alert">
          {error}
        </div>
      )}
      {!isTauri() && (
        <div className="notice">
          Open the Windows app to inspect services and save device settings.
        </div>
      )}
      {!setup && loaded && isTauri() && services.length === 0 && (
        <p>No known ASUS utility services were found.</p>
      )}
      {!setup &&
        services.map((service) => (
          <section className="card service-row" key={service.id}>
            <div>
              <div className="section-label">
                <h2>{service.title}</h2>
                <span className="tag">
                  {service.state} · {service.startMode}
                </span>
              </div>
              <code>{service.id}</code>
              <p className="hint">{service.consequence}</p>
            </div>
            <button
              className="tool-action"
              disabled={
                !service.manageable ||
                busy ||
                !["Running", "Stopped"].includes(service.state)
              }
              onClick={() =>
                setPending({
                  service,
                  action: service.state === "Running" ? "stop" : "start",
                })
              }
            >
              {service.manageable
                ? service.state === "Running"
                  ? "Stop"
                  : "Start"
                : "Protected"}
            </button>
          </section>
        ))}
      <dialog
        ref={dialog}
        onCancel={(e) => {
          if (busy) e.preventDefault();
          else {
            setPending(null);
            setSaveConsent(false);
          }
        }}
      >
        <ShieldCheck size={26} />
        <h2>
          {pending
            ? `${pending.action === "stop" ? "Stop" : "Start"} ${pending.service.title}?`
            : "Save a device-settings snapshot?"}
        </h2>
        <p>
          {pending
            ? pending.action === "stop"
              ? pending.service.consequence
              : "This starts the vendor service again and may re-enable background features or override device settings."
            : "This saves readable device settings and service status in your local Armourless data folder. It does not copy all profiles, change hardware or remove software."}
        </p>
        {pending && (
          <p className="hint">
            Windows will ask for administrator approval for this exact service.
            Startup type stays unchanged. Use the opposite action to restore its
            running state.
          </p>
        )}
        <div className="dialog-actions">
          <button
            disabled={busy}
            onClick={() => {
              setPending(null);
              setSaveConsent(false);
            }}
          >
            Cancel
          </button>
          <button
            className="primary"
            disabled={busy}
            onClick={() => void act()}
          >
            {busy ? "Working…" : "Confirm"}
          </button>
        </div>
      </dialog>
    </div>
  );
}
