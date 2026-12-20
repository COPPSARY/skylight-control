import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
type Status = { listener: string; observed: boolean; fallback: string };
export function HotkeySettings() {
  const [status, setStatus] = useState<Status | null>(null),
    [error, setError] = useState("");
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    const refresh = () => {
      void invoke<Status>("hotkey_status")
        .then((s) => {
          if (active) setStatus(s);
        })
        .catch((e) => {
          if (active) setError(String(e));
        });
    };
    refresh();
    const timer = setInterval(refresh, 2000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, []);
  async function select(shortcut: string) {
    try {
      await invoke("set_panel_shortcut", { shortcut });
      setStatus(await invoke("hotkey_status"));
      setError("");
    } catch (e) {
      setError(String(e));
    }
  }
  return (
    <section className="card">
      <h2>Panel shortcut</h2>
      <div className="setting-row">
        <div>
          <strong>M4 / ASUS control key</strong>
          <p>Shows or hides the mini panel while Armourless is running.</p>
        </div>
        <span className="tag">
          {status?.observed ? "Key detected" : "Not verified"}
        </span>
      </div>
      <p className="hint">
        {isTauri()
          ? (status?.listener ?? "Checking event listener…")
          : "Open the Windows app to use global shortcuts."}
      </p>
      <label htmlFor="panel-shortcut">Fallback shortcut</label>
      <select
        id="panel-shortcut"
        disabled={!status}
        value={status?.fallback ?? "Ctrl+Shift+F12"}
        onChange={(e) => void select(e.target.value)}
      >
        <option>Ctrl+Shift+F12</option>
        <option>Ctrl+Alt+F12</option>
      </select>
      <p className="hint">
        Existing vendor software may also respond to M4. No services or key
        mappings are changed automatically. Other models need a compatible ASUS
        event provider.
      </p>
      {error && <p role="alert">{error}</p>}
    </section>
  );
}
