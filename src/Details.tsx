import { useEffect, useState } from "react";
import { call, type HotkeyStatus, type Service, type State } from "./api";
import { Segmented, Toggle } from "./Segmented";
import { replaceConfirm } from "./conflicts";
import { FanCurve } from "./FanCurve";

type Confirm = { title: string; body: string; action: string; run: () => Promise<void> };

/** Optional side pane: extra information only. Every control lives in the panel. */
export function Details({ s, onConfirm, say, onHint, refresh, onPending }: { s: State; onConfirm: (c: Confirm) => void; say: (t: string, e?: boolean) => void; onHint: (t: string) => void; refresh: () => void; onPending: (p: { key: string; target: unknown; text: string } | null) => void }) {
  async function run(cmd: string, args: Record<string, unknown>, text: string) {
    onPending({ key: "auto", target: null, text });
    try {
      await call(cmd, args);
    } catch (e) {
      say(String(e), true);
    } finally {
      onPending(null);
      refresh();
    }
  }
  const lo = s.display ? Math.min(...s.display.rates) : 60;
  const hi = s.display ? Math.max(...s.display.rates) : 60;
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
            <Toggle label="Run on startup" hint="Opens the Armourless panel when you sign in to Windows." on={s.autostart} onHint={onHint}
              onChange={(on) => call("set_autostart", { on }).then(refresh, (e) => say(String(e), true))} />
          </div>
        </Group>

        {s.modeSupported && s.mode != null && (
          <Group title={`Tuning · ${["Balanced", "Turbo", "Silent"][s.mode]}`}>
            {s.powerCapSupported && (
              <div className="fans">
                <span className="row-label small">Sustained power cap</span>
                <Segmented
                  label="Sustained power cap"
                  options={[null, 45, 35, 25].map((w) => ({
                    value: w ?? 0,
                    label: w ? `${w} W` : "Off",
                    hint: w ? `Caps sustained power at ${w} W in this mode: cooler and quieter, slower in long heavy tasks.` : "The laptop's own power limit.",
                  }))}
                  value={s.powerCap ?? 0}
                  onHint={onHint}
                  onChange={(w) => {
                    const mode = s.mode!;
                    if (!w) return void run("set_power_cap", { mode, watts: null, confirmed: false }, "");
                    onConfirm({
                      title: `Cap power at ${w} W in ${["Balanced", "Turbo", "Silent"][mode]}?`,
                      body: "Long heavy tasks like games and exports will run slower; the laptop runs cooler and quieter. A cap only ever lowers the limit. Choose Off to return to the laptop's own limit.",
                      action: "Cap power",
                      run: () => run("set_power_cap", { mode, watts: w, confirmed: true }, `Applying ${w} W cap…`),
                    });
                  }}
                />
              </div>
            )}
            <FanCurve mode={s.mode} temp={s.cpuTemp} onConfirm={onConfirm} say={say} onHint={onHint} refresh={refresh} />
          </Group>
        )}

        <Group title="Microphone">
          {s.micMuted != null && (
            <div className="item">
              <Toggle label="Microphone" hint="Same as the M3 key. Turns every microphone off or on for all apps." on={!s.micMuted} onHint={onHint}
                onChange={(on) => run("set_mic_muted", { on: !on }, "")} />
            </div>
          )}
        </Group>

        <Group title="When plugging in or unplugging">
          {s.display && s.display.rates.length > 1 && (
            <div className="item">
              <Toggle label="Refresh rate follows power" hint={`${lo} Hz on battery, ${hi} Hz when plugged in.`} on={s.autoHz} onHint={onHint}
                onChange={(on) => run("set_auto_hz", { on }, on ? "Changing refresh rate… screen may blink" : "")} />
            </div>
          )}
          {s.gpu && (
            <div className="item">
              <Toggle label="GPU off on battery" hint="Offers Eco when you unplug (asks each time) and turns the GPU back on when you plug in." on={s.autoGpu} onHint={onHint}
                onChange={(on) => {
                  if (!on) return void run("set_auto_gpu", { on: false, confirmed: false }, "");
                  if (s.gpu === "ultimate") return say("Switch the GPU to Standard and restart first.", true);
                  onConfirm({
                    title: "Turn the GPU off on battery?",
                    body: "When you unplug, Armourless offers to switch to Eco and asks each time. When you plug in, it turns the GPU back on. Apps using the discrete GPU may close when it turns off.",
                    action: "Turn on",
                    run: () => run("set_auto_gpu", { on: true, confirmed: true }, s.ac === false && s.gpu === "standard" ? "Turning off the discrete GPU… up to 20 s" : ""),
                  });
                }} />
            </div>
          )}
          <p className="muted note">Mode is remembered separately for battery and plugged in.</p>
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
          {s.bios && <Item k="BIOS" v={`${s.bios}${s.biosDate ? ` · ${new Date(s.biosDate).toLocaleDateString(undefined, { month: "short", year: "numeric" })}` : ""}`} />}
          {s.modelCode && (
            <div className="item">
              <span className="muted">Official updates</span>
              <span className="links">
                <button className="btn small" title={`Opens the manufacturer's BIOS page for ${s.modelCode}`} onClick={() => call("open_support", { page: "bios" }).catch((e) => say(String(e), true))}>BIOS</button>
                <button className="btn small" title={`Opens the manufacturer's driver page for ${s.modelCode}`} onClick={() => call("open_support", { page: "drivers" }).catch((e) => say(String(e), true))}>Drivers</button>
              </span>
            </div>
          )}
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
            if (svc.replaces)
              return (
                <div className="svc" key={svc.id} title={svc.consequence}>
                  <div className="svc-text">
                    <span>Hotkeys and popups</span>
                    <span className="muted">{on ? "ASUS and Armourless" : "Armourless · ASUS stopped"}</span>
                  </div>
                  <button className="btn small" disabled={working === svc.id || (on && hotkey?.listener === "unavailable")}
                    onClick={() => onConfirm(replaceConfirm(svc, say, () => loadServices()))}>
                    {on ? "Use Armourless" : "Restore ASUS"}
                  </button>
                </div>
              );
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
