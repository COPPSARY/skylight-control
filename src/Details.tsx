import { useEffect, useState } from "react";
import { call, type HotkeyStatus, type Service, type State } from "./api";
import { Toggle } from "./Segmented";

type Confirm = { title: string; body: string; action: string; run: () => Promise<void> };

/** Optional side pane: extra information only. Every control lives in the panel. */
export function Details({ s, onConfirm, say, onHint, refresh }: { s: State; onConfirm: (c: Confirm) => void; say: (t: string, e?: boolean) => void; onHint: (t: string) => void; refresh: () => void }) {
  const [services, setServices] = useState<Service[] | null>(null);
  const [hotkey, setHotkey] = useState<HotkeyStatus | null>(null);
  const [working, setWorking] = useState<string | null>(null);
  const loadServices = () => call<Service[]>("list_services").then(setServices).catch(() => setServices([]));
  useEffect(() => {
    loadServices();
    call<HotkeyStatus>("hotkey_status").then(setHotkey).catch(() => {});
  }, []);

  const gpuName = { eco: "Eco", standard: "Standard", ultimate: "Ultimate" }[s.gpu ?? "standard"];
  const running = services?.filter((x) => x.state === "Running").length ?? 0;

  return (
    <aside className="details" aria-label="Details">
      <div className="details-scroll">
        <Group title="General">
          <div className="item">
            <Toggle label="Start with Windows" hint="Starts quietly in the tray when you sign in. Press M4 or click the tray icon to open." on={s.autostart} onHint={onHint}
              onChange={(on) => call("set_autostart", { on }).then(refresh, (e) => say(String(e), true))} />
          </div>
        </Group>

        <Group title="Battery">
          <Item k="Level" v={s.battery != null ? `${s.battery}%${s.power?.charging ? " · charging" : s.ac ? " · plugged in" : " · on battery"}` : "—"} />
          {s.power?.health != null && <Item k="Health" v={`${s.power.health}%`} hint="Full-charge capacity compared with the battery's original design capacity. Below about 80% you'll notice shorter runtime." onHint={onHint} />}
          {s.power?.fullMwh != null && <Item k="Capacity" v={`${(s.power.fullMwh / 1000).toFixed(1)} Wh${s.power.designMwh ? ` of ${(s.power.designMwh / 1000).toFixed(1)} Wh` : ""}`} />}
          {s.power?.rateMw != null && s.power.rateMw !== 0 && <Item k={s.power.rateMw > 0 ? "Charging at" : "Drawing"} v={`${(Math.abs(s.power.rateMw) / 1000).toFixed(1)} W`} />}
          {s.power?.cycles != null && <Item k="Charge cycles" v={String(s.power.cycles)} />}
        </Group>

        <Group title="This laptop">
          <Item k="Model" v={s.model} />
          <Item k="Firmware" v={s.driver ? "Not connected" : "Connected"} />
          <Item k="GPU mode" v={s.gpuRestartPending ? `${gpuName} after restart` : gpuName} />
          <Item k="Keyboard lighting" v={s.keyboardSupported ? "Detected" : "Not found"} />
          {s.display && <Item k="Built-in display" v={`${s.display.hz} Hz · ${s.display.rates.join(" / ")} Hz available`} />}
        </Group>

        <Group title="Sensors">
          <Item k="CPU temperature" v={s.cpuTemp != null ? `${s.cpuTemp} °C` : "—"} />
          <Item k="GPU temperature" v={s.gpuTemp != null ? `${s.gpuTemp} °C` : s.gpu === "eco" ? "GPU off" : "GPU idle"} />
          <Item k="CPU fan" v={s.cpuFan != null ? `${s.cpuFan.toLocaleString()} rpm` : "—"} />
          <Item k="GPU fan" v={s.gpuFan != null ? `${s.gpuFan.toLocaleString()} rpm` : "—"} />
        </Group>

        <Group title="Keys">
          <Item
            k="M4 · Fn+F5"
            v={{ starting: "Starting…", listening: "Ready", working: "Working", unavailable: "Unavailable" }[hotkey?.listener ?? "starting"]}
            hint={hotkey?.listener === "unavailable" ? hotkey.detail : "M4 shows or hides this panel. Fn+F5 cycles Balanced, Turbo and Silent."}
            onHint={onHint}
          />
          {hotkey?.shortcuts.map((b) => (
            <div className="item" key={b.keys}>
              <span className="muted">{b.action}</span>
              <kbd className={b.ok ? "" : "taken"} title={b.ok ? undefined : "Another app already uses this shortcut"}>{b.keys.replace(/\+/g, " ")}</kbd>
            </div>
          ))}
        </Group>

        <Group title={`Background services${services ? ` · ${running} running` : ""}`}>
          {!services && <p className="muted">Loading…</p>}
          {services?.length === 0 && <p className="muted">No vendor services found.</p>}
          {services?.map((svc) => {
            const on = svc.state === "Running";
            return (
              <div className="svc" key={svc.id} title={svc.consequence}>
                <div className="svc-text">
                  <span>{svc.title}</span>
                  <span className="muted">{on ? "Running" : svc.state}{!svc.manageable && " · Protected"}</span>
                </div>
                {svc.manageable && (
                  <button
                    className="btn small"
                    disabled={working === svc.id}
                    onClick={() =>
                      onConfirm({
                        title: `${on ? "Stop" : "Start"} ${svc.title}?`,
                        body: `${svc.consequence} Windows will ask for administrator approval. Startup settings stay unchanged, so it returns after a restart.`,
                        action: on ? "Stop" : "Start",
                        run: async () => {
                          setWorking(svc.id);
                          try {
                            await call("change_service", { id: svc.id, action: on ? "stop" : "start", confirmed: true });
                            say(`${svc.title} ${on ? "stopped" : "started"}.`);
                          } catch (e) {
                            say(String(e), true);
                          }
                          setWorking(null);
                          loadServices();
                        },
                      })
                    }
                  >
                    {working === svc.id ? <><span className="spinner" aria-hidden />{on ? "Stopping…" : "Starting…"}</> : on ? "Stop" : "Start"}
                  </button>
                )}
              </div>
            );
          })}
        </Group>
      </div>
    </aside>
  );
}

function Group({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="group">
      <h3>{title}</h3>
      <div className="group-body">{children}</div>
    </section>
  );
}
function Item({ k, v, hint, onHint }: { k: string; v: string; hint?: string; onHint?: (t: string) => void }) {
  return (
    <div className="item" onPointerEnter={hint ? () => onHint?.(hint) : undefined} onPointerLeave={hint ? () => onHint?.("") : undefined}>
      <span className="muted">{k}</span>
      <span className="item-v">{v}</span>
    </div>
  );
}
