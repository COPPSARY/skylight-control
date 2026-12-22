import { AudioPane } from "./AudioPane";
import { Headphones, Headset, AudioLines, Bluetooth } from "lucide-react";
import { call } from "./api";
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Keyboard, Mouse, RefreshCw, X, BatteryCharging, Battery, Unplug } from "lucide-react";
import { native } from "./api";
import { Choice, Dropdown, Switch, Tile, Setting, Slider } from "./WorkspaceControls";
import {
  Boxes,
  Gauge,
  Orbit,
  Radio,
  Sun,
  Palette,
  AlarmClock,
  BatteryLow,
  Monitor,
  Sparkles,
  RotateCcw,
  Archive,
  History,
  Save,
  Crosshair,
  MousePointerClick,
  Command,
  Plug,
} from "lucide-react";
import {
  defaultLight,
  defaultMouse,
  devicesApi,
  type Accessory,
  type Profile,
  type Rules,
  type Light,
  type useDevices,
} from "./devices";

const rows = [
  "Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12",
  "` 1 2 3 4 5 6 7 8 9 0 - = Bksp Ins",
  "Tab Q W E R T Y U I O P [ ] \\ Del",
  "Caps A S D F G H J K L ; ' Enter PgUp",
  "Shift Z X C V B N M , . / RShift ↑ PgDn",
  "Ctrl Win Alt Space RAlt Fn RCtrl ← ↓ →",
].map((s) => s.split(" "));
const keys = rows.flat();
const widths: Record<string, number> = {
  Bksp: 2,
  Tab: 1.5,
  Caps: 1.75,
  Enter: 2.25,
  Shift: 2.25,
  RShift: 1.75,
  Space: 6.25,
  Ctrl: 1.25,
  Win: 1.25,
  Alt: 1.25,
  "\\": 1.5,
};
const buttons = ["Right click", "Middle click", "Back", "Forward", "DPI switch", "Scroll up", "Scroll down"];
const actions = [
  "Play / pause",
  "Mute",
  "Volume up",
  "Volume down",
  "Next track",
  "Previous track",
  ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ",
];
const hex = (c: number[]) => "#" + c.map((n) => n.toString(16).padStart(2, "0")).join("");
const rgb = (s: string) => [1, 3, 5].map((i) => parseInt(s.slice(i, i + 2), 16));
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export function Devices({ manager, close }: { manager: ReturnType<typeof useDevices>; close: () => void }) {
  const [selected, select] = useState<string>();
  const { devices: hid, audio, error, set } = manager;
  const generic = audio.filter((d) => d.kind === "audio");
  const devices = [...hid, ...audio.filter((d) => d.kind !== "audio")];
  const id = selected ?? devices[0]?.id ?? generic[0]?.id;
  const device = devices.find((d) => d.id === id) ?? generic.find((d) => d.id === id);
  useEffect(() => {
    if (!selected && device && (native || hid.length)) select(device.id);
  }, [selected, device, hid.length]);
  const [revision, reload] = useState(0);
  return (
    <aside className="details workspace devices" aria-label="My devices">
      <div className="workspace-head" data-tauri-drag-region>
        <Tile icon={Boxes} tint="#5e5ce6" />
        <strong>My devices</strong>
        <span className="spacer" />
        {generic.length > 0 && (
          <Dropdown
            label="Other Windows audio"
            placeholder="Windows audio"
            value={device?.kind === "audio" ? device.id : null}
            options={generic.map((d) => ({ value: d.id, label: d.model }))}
            change={select}
          />
        )}
        {native && (
          <button
            className="icon"
            aria-label="Bluetooth settings"
            onClick={() => call("open_support", { page: "bluetooth" })}
          >
            <Bluetooth size={15} />
          </button>
        )}
        {
          <button
            className="icon"
            aria-label="Reload device"
            onClick={() => {
              void manager.refreshAudio();
              reload((v) => v + 1);
            }}
          >
            <RefreshCw size={14} />
          </button>
        }
        <button className="icon" aria-label="Close devices" onClick={close}>
          <X size={16} />
        </button>
      </div>
      <div className="device-list">
        {devices.map((d) => {
          const Icon =
            d.kind === "hammerhead"
              ? Headset
              : d.kind === "q45"
                ? Headphones
                : d.kind === "audio"
                  ? AudioLines
                  : d.kind === "mouse"
                    ? Mouse
                    : Keyboard;
          const Power = "charging" in d && d.charging ? BatteryCharging : Battery;
          return (
            <button key={d.id} aria-pressed={device?.id === d.id} onClick={() => select(d.id)}>
              <Tile
                icon={Icon}
                tint={
                  d.kind === "hammerhead"
                    ? "#28b659"
                    : d.kind === "q45"
                      ? "#32ade6"
                      : d.model.startsWith("Razer")
                        ? "#28b659"
                        : d.kind === "mouse"
                          ? "#0a84ff"
                          : "#bf5af2"
                }
              />
              <span>
                <strong title={d.model}>{d.model}</strong>
                <small title={"revision" in d ? "HID revision " + d.revision : d.model}>{d.connection}</small>
              </span>
              {d.battery != null && (
                <span className={d.battery <= 20 ? "problem" : "charge"}>
                  <Power size={15} aria-label={"charging" in d && d.charging ? "Charging" : "Battery"} />
                  {d.battery}%
                </span>
              )}
            </button>
          );
        })}
      </div>
      {!device ? (
        <div className="no-items" role="status">
          <Unplug size={18} />
          {error ||
            manager.audioError ||
            (selected ? "Disconnected · Waiting for reconnection" : "Connect a mouse, keyboard or headset")}
        </div>
      ) : "endpoints" in device ? (
        <AudioPane key={device.id + "-" + revision} device={device} apply={manager.apply} />
      ) : !device.capabilities.length ? (
        <p className="no-items">{device.error || "Configuration unavailable on this connection. Try USB."}</p>
      ) : (
        <Editor
          key={device.id + "-" + revision}
          d={device}
          onRules={(rules) => set((list) => list.map((item) => (item.id === device.id ? { ...item, rules } : item)))}
        />
      )}
    </aside>
  );
}

function Editor({ d, onRules }: { d: Accessory; onRules: (r: Rules) => void }) {
  const [base, saved] = useState<Profile>();
  const [draft, edit] = useState<Profile>();
  const [busy, setBusy] = useState(true);
  const [message, say] = useState("");
  const [error, fail] = useState("");
  const [tab, choose] = useState(d.kind === "mouse" ? "Performance" : "Lighting");
  const [selection, select] = useState<number[]>([]);
  const [button, pick] = useState("Back");
  const id = d.id;
  const has = (cap: string) => d.capabilities.includes(cap);
  const mouse = d.kind === "mouse";
  const dirty = !same(draft, base);
  const razer = has("razer");
  const tabs = razer
    ? ["Performance", "Logo", "Buttons"]
    : [...(mouse ? ["Performance"] : []), "Lighting", ...(has("mapping") ? ["Mapping"] : []), "Power", "Automation"];
  useEffect(() => {
    let alive = true;
    const load = () =>
      devicesApi<Profile>("read_device", { id })
        .then((c) => {
          if (alive) {
            saved(c);
            edit(c);
          }
        })
        .catch((e) => {
          if (alive) fail(String(e));
        })
        .finally(() => {
          if (alive) setBusy(false);
        });
    load();
    return () => {
      alive = false;
    };
  }, [id]);
  useEffect(() => {
    if (!native || dirty || busy) return;
    const sub = listen<string>("device-configuration", (e) => {
      if (e.payload === id) say("Device settings changed. Reload to refresh.");
    });
    return () => {
      sub.then((off) => off());
    };
  }, [id, dirty, busy]);
  if (!draft || !base)
    return (
      <p className={error ? "problem" : "no-items"} role="status">
        {error || "Reading device…"}
      </p>
    );
  const c = draft;
  const light = c.light ?? defaultLight;
  const m = c.mouse;
  const maximum = /Elite$| Viper$/.test(d.model) ? 16000 : 20000;
  const slots = Array.from({ length: d.profiles }, (_, i) => i);
  function patch(values: Partial<Profile>) {
    edit({ ...c, ...values });
    fail("");
    say("");
  }
  function lighting(values: Partial<Light>) {
    patch({ light: { ...light, ...values } });
  }
  function cancel() {
    edit(base);
    say("");
    fail("");
    select([]);
  }
  async function run(work: () => Promise<string>) {
    setBusy(true);
    fail("");
    say("");
    try {
      say(await work());
    } catch (e) {
      fail(String(e));
    } finally {
      setBusy(false);
    }
  }
  function save(config: Profile) {
    run(async () => {
      const current = await devicesApi<Profile>("apply_device", { id, config, base });
      saved(current);
      edit(current);
      select([]);
      return native ? "Saved · Reload to check device values" : "Saved in preview";
    });
  }
  function rule(values: Partial<Rules>) {
    run(async () => {
      onRules(await devicesApi<Rules>("set_device_rules", { id, rules: { ...d.rules, ...values } }));
      return "Automation saved";
    });
  }
  function reset() {
    patch({
      sleep: 5,
      low: has("threshold") ? 20 : c.low,
      light: defaultLight,
      bindings: has("mapping") ? {} : c.bindings,
      mouse: m ? { ...defaultMouse, ...(!has("sensor") ? { lift: m.lift, snapping: m.snapping } : {}) } : null,
      ...(has("oled") ? { oled: true, oledBrightness: 75, animation: 0 } : {}),
    });
  }
  const target = mouse ? button : String(selection[0]);
  function bind(value: string) {
    const bindings = { ...c.bindings };
    for (const source of mouse ? [button] : selection.map(String)) {
      if (value) bindings[source] = value;
      else delete bindings[source];
    }
    patch({ bindings });
  }
  function paint(color: number[]) {
    if (mouse || !selection.length)
      return lighting({ color, keys: [], effect: light.effect === "Per key" ? "Static" : light.effect });
    lighting({
      effect: "Per key",
      keys: keys.map((_, i) => (selection.includes(i) ? color : (light.keys[i] ?? light.color))),
    });
  }
  return (
    <>
      <div className="profile-bar">
        {!razer && (
          <Dropdown
            label="Onboard profile"
            disabled={busy || dirty}
            value={c.profile}
            options={slots.map((i) => ({ value: i, label: "Profile " + (i + 1) }))}
            change={(profile) => save({ ...c, profile })}
          />
        )}
        <button
          className="link"
          disabled={busy || dirty}
          onClick={() =>
            run(async () => {
              await devicesApi("backup_profile", { id });
              return "Backup saved locally";
            })
          }
        >
          <Archive size={13} /> Back up
        </button>
        <button
          className="link"
          disabled={busy || dirty}
          onClick={() =>
            run(async () => {
              const profile = await devicesApi<Profile>("load_profile", { id, slot: c.profile });
              edit(profile);
              return "Backup loaded for review";
            })
          }
        >
          <History size={13} /> Restore backup
        </button>
        <span className="spacer" />
        {!razer && (
          <button className="link" disabled={busy} onClick={reset} title="Stage Armourless defaults for this profile">
            <RotateCcw size={13} /> Restore defaults
          </button>
        )}
      </div>
      <div className="workspace-tabs" role="group" aria-label="Device controls">
        {tabs.map((t) => (
          <button key={t} aria-pressed={tab === t} onClick={() => choose(t)}>
            {t}
          </button>
        ))}
      </div>
      <div className="details-scroll" key={tab}>
        <fieldset disabled={busy}>
          {d.error && <p className="problem">{d.error}</p>}
          {razer && m && tab === "Performance" && (
            <>
              <div className="audio-label">
                <Tile icon={Crosshair} tint="#0a84ff" />
                <strong>Sensitivity</strong>
                <span className="caption">50–{maximum.toLocaleString()} DPI</span>
              </div>
              <div className="dpi">
                {m.dpi.map((v, i) => (
                  <div key={i}>
                    <label>{i ? "Vertical" : "Horizontal"} DPI</label>
                    <input
                      type="number"
                      aria-label={i ? "Vertical DPI" : "Horizontal DPI"}
                      min={50}
                      max={maximum}
                      step={50}
                      value={v}
                      onChange={(e) => patch({ mouse: { ...m, dpi: m.dpi.map((x, j) => (i === j ? +e.target.value : x)) } })}
                    />
                  </div>
                ))}
              </div>
              <Setting icon={Radio} tint="#5e5ce6" label="Polling rate">
                <Choice
                  label="Polling rate"
                  values={[125, 500, 1000]}
                  value={m.polling}
                  format={(n) => n + " Hz"}
                  change={(polling) => patch({ mouse: { ...m, polling } })}
                />
              </Setting>
              {has("battery") && (
                <Switch
                  icon={BatteryLow}
                  tint="#ff9f0a"
                  label="Notify at 20% battery or less"
                  on={d.rules.notify}
                  change={(notify) => rule({ notify })}
                />
              )}
            </>
          )}
          {razer &&
            tab === "Logo" &&
            (c.light ? (
              <>
                <Setting icon={Palette} tint="#bf5af2" label="Logo effect">
                  <Choice
                    label="Logo effect"
                    values={
                      base.light?.effect === "Unchanged"
                        ? ["Unchanged", "Static", "Cycle", "Off"]
                        : ["Static", "Cycle", "Off"]
                    }
                    value={light.effect}
                    change={(effect) =>
                      lighting({ effect, ...(effect === "Unchanged" ? { color: base.light!.color } : {}) })
                    }
                  />
                </Setting>
                <Setting icon={Sun} tint="#ff9f0a" label="Brightness">
                  <Slider
                    label="Logo brightness"
                    value={light.brightness}
                    change={(brightness) => lighting({ brightness })}
                  />
                  <span>{light.brightness}%</span>
                </Setting>
                <div className="item">
                  <span className="row-label">
                    <Tile icon={Sparkles} tint="#32ade6" />
                    Static color
                  </span>
                  {["#30d158", "#0a84ff", "#ff9f0a", "#ff453a", "#bf5af2", "#ffffff"].map((col) => (
                    <button
                      className="swatch big"
                      key={col}
                      aria-label={"Logo " + col}
                      aria-pressed={light.effect === "Static" && hex(light.color) === col}
                      style={{ background: col }}
                      onClick={() => lighting({ effect: "Static", color: rgb(col) })}
                    />
                  ))}
                  <label className="color-input">
                    <input
                      aria-label="Custom logo color"
                      type="color"
                      value={hex(light.color)}
                      onChange={(e) => lighting({ effect: "Static", color: rgb(e.target.value) })}
                    />
                  </label>
                </div>
                <p className="caption">
                  Brightness comes from the mouse. Color and effect show the last preset saved in Armourless.
                </p>
              </>
            ) : (
              <p className="caption">Logo brightness could not be read. Lighting controls are unavailable.</p>
            ))}
          {razer && tab === "Buttons" && (
            <div className="group-body">
              <p>Use Razer Synapse to remap buttons. Close Synapse before editing the mouse in Armourless.</p>
              <p>
                <button
                  className="btn small"
                  onClick={() =>
                    native
                      ? call("open_support", { page: "synapse" }).catch((e) => fail(String(e)))
                      : say("Windows app only")
                  }
                >
                  Get Razer Synapse
                </button>
              </p>
            </div>
          )}
          {!razer && m && tab === "Performance" && (
            <>
              <div className="item">
                <span className="row-label">
                  <Tile icon={Crosshair} tint="#0a84ff" />
                  DPI stages
                </span>
                <span className="caption">100–42,000 · Steps of 50</span>
                <Choice
                  label="DPI stage count"
                  values={[2, 3, 4]}
                  value={m.dpi.length}
                  change={(count) =>
                    patch({
                      mouse: {
                        ...m,
                        active: Math.min(count, m.active),
                        dpi: defaultMouse.dpi.slice(0, count).map((n, i) => m.dpi[i] ?? n),
                      },
                    })
                  }
                />
              </div>
              <div className="dpi">
                {m.dpi.map((v, i) => (
                  <div
                    key={i}
                    style={{ "--stage": ["#40c8e0", "#0a84ff", "#bf5af2", "#ff9f0a"][i] } as React.CSSProperties}
                    className={m.active === i + 1 ? "active" : ""}
                  >
                    <label>
                      <input
                        name="active"
                        type="radio"
                        checked={m.active === i + 1}
                        onChange={() => patch({ mouse: { ...m, active: i + 1 } })}
                      />
                      Stage {i + 1}
                    </label>
                    <input
                      type="number"
                      min={100}
                      max={42000}
                      step={50}
                      value={v || ""}
                      aria-label={"DPI " + (i + 1)}
                      onChange={(e) => patch({ mouse: { ...m, dpi: m.dpi.map((n, j) => (i === j ? +e.target.value : n)) } })}
                    />
                  </div>
                ))}
              </div>
              <Setting icon={Radio} tint="#5e5ce6" label="Polling rate">
                <Choice
                  label="Polling rate"
                  value={m.polling}
                  values={[125, 250, 500, 1000]}
                  format={(v) => v + " Hz"}
                  change={(polling) => patch({ mouse: { ...m, polling } })}
                />
              </Setting>
              {has("sensor") && (
                <>
                  <Setting icon={Orbit} tint="#32ade6" label="Lift-off distance">
                    <Choice
                      label="Lift-off distance"
                      value={m.lift}
                      values={[0, 1]}
                      format={(v) => (v ? "High" : "Low")}
                      change={(lift) => patch({ mouse: { ...m, lift } })}
                    />
                  </Setting>
                  <Switch
                    icon={Gauge}
                    tint="#ff9f0a"
                    label="Angle snapping"
                    on={m.snapping}
                    change={(snapping) => patch({ mouse: { ...m, snapping } })}
                  />
                </>
              )}
            </>
          )}
          {!mouse && has("perKey") && (tab === "Lighting" || tab === "Mapping") && (
            <>
              <div className="keyboard-map" aria-label="Azoth ANSI layout">
                {rows.map((row, r) => (
                  <div key={r}>
                    {row.map((key) => {
                      const i = keys.indexOf(key);
                      return (
                        <button
                          key={i}
                          aria-label={"Key " + key}
                          disabled={tab === "Mapping" && key === "Fn"}
                          aria-pressed={selection.includes(i)}
                          data-mapped={!!c.bindings[i]}
                          style={{ flex: widths[key] ?? 1, borderBottomColor: hex(light.keys[i] ?? light.color) }}
                          onClick={() => select((a) => (a.includes(i) ? a.filter((k) => k !== i) : [...a, i]))}
                        >
                          {key}
                        </button>
                      );
                    })}
                  </div>
                ))}
              </div>
              <div className="item">
                <span className="caption">
                  {selection.length
                    ? selection.length + " keys selected"
                    : tab === "Mapping"
                      ? "Select keys to remap"
                      : "Select keys to paint, or edit all keys"}
                </span>
                <button className="link" onClick={() => select([])}>
                  Clear selection
                </button>
              </div>
            </>
          )}
          {tab === "Lighting" && (
            <>
              {!c.light && <p className="caption">Current colors unavailable. Editing starts a new preset.</p>}
              <div className="item">
                <label className="color-input">
                  Color
                  <input
                    type="color"
                    value={hex(light.keys[selection[0]] ?? light.color)}
                    onChange={(e) => paint(rgb(e.target.value))}
                  />
                </label>
                {["#fa5368", "#ffbb32", "#4ae2af", "#4aa4ff", "#ab81ff", "#ffffff"].map((s) => (
                  <button
                    key={s}
                    className="swatch big"
                    aria-pressed={s === hex(light.keys[selection[0]] ?? light.color)}
                    aria-label={"Paint " + s}
                    style={{ background: s }}
                    onClick={() => paint(rgb(s))}
                  />
                ))}
                <span
                  className={"color-preview " + light.effect}
                  style={{ backgroundColor: hex(light.color), opacity: light.effect === "Off" ? 0 : light.brightness / 100 }}
                />
              </div>
              <Setting icon={Palette} tint="#bf5af2" label="Effect">
                <Choice
                  label="Lighting effect"
                  values={[
                    "Static",
                    "Breathing",
                    "Cycle",
                    "Reactive",
                    ...(mouse ? ["Battery", "Off"] : ["Wave"]),
                    ...(light.keys.length ? ["Per key"] : []),
                  ]}
                  value={light.effect}
                  change={(effect) => {
                    select([]);
                    lighting({ effect, keys: [] });
                  }}
                />
              </Setting>
              <Setting icon={Sun} tint="#ff9f0a" label={"Brightness · " + light.brightness + "%"}>
                <Slider label="Brightness" value={light.brightness} change={(brightness) => lighting({ brightness })} />
              </Setting>
              {!mouse && (
                <Setting icon={Gauge} tint="#32ade6" label="Speed">
                  <Choice
                    label="Lighting speed"
                    value={light.speed}
                    values={[0, 1, 2]}
                    format={(i) => ["Slow", "Medium", "Fast"][i]}
                    change={(speed) => lighting({ speed })}
                  />
                </Setting>
              )}
              {light.keys.length > 0 && (
                <p className="caption">Per-key colors use direct mode. Keep Armourless running to reapply on reconnect.</p>
              )}
            </>
          )}
          {tab === "Mapping" && (
            <>
              {mouse && (
                <>
                  <p className="caption">Left click is protected.</p>
                  <Setting icon={MousePointerClick} tint="#0a84ff" label="Button">
                    <Dropdown label="Button" value={button} options={buttons.map((b) => ({ value: b, label: b }))} change={pick} />
                  </Setting>
                </>
              )}
              <Setting icon={Command} tint="#5e5ce6" label="Assign action">
                <Dropdown
                  label="Assign action"
                  disabled={!mouse && !selection.length}
                  placeholder="Select keys first"
                  value={!mouse && !selection.length ? null : (c.bindings[target] ?? "")}
                  options={[
                    "",
                    ...actions,
                    ...(mouse
                      ? [...buttons.filter((b) => b !== button), "F13", "F14", "F15", "F16"]
                      : ["Ctrl+C", "Ctrl+V", "Ctrl+Z", "Ctrl+A", "Ctrl+S", "Ctrl+X"]),
                  ].map((a) => ({ value: a, label: a || "Default" }))}
                  change={bind}
                />
              </Setting>
              {Object.entries(c.bindings).map(([key, value]) => (
                <div key={key} className="item">
                  <span>{mouse ? key : keys[+key]}</span>
                  <kbd>{value}</kbd>
                </div>
              ))}
            </>
          )}
          {tab === "Power" && (
            <>
              <Setting icon={AlarmClock} tint="#5e5ce6" label="Sleep after">
                <Choice
                  label="Sleep after"
                  value={c.sleep}
                  values={[1, 2, 3, 5, 10, 0]}
                  format={(n) => (n ? n + " min" : "Never")}
                  change={(sleep) => patch({ sleep })}
                />
              </Setting>
              {has("threshold") && (
                <Setting icon={BatteryLow} tint="#ff9f0a" label="Low battery warning">
                  <Choice
                    label="Low battery warning"
                    value={c.low}
                    values={[0, 10, 20, 30, 40, 50]}
                    format={(n) => (n ? n + "%" : "Off")}
                    change={(low) => patch({ low })}
                  />
                </Setting>
              )}
              {has("oled") && (
                <>
                  <Setting icon={Monitor} tint="#0a84ff" label="OLED display">
                    <Choice
                      label="OLED display"
                      value={c.oled === null ? null : +c.oled}
                      values={[0, 1]}
                      format={(n) => (n ? "On" : "Off")}
                      change={(v) => patch({ oled: !!v })}
                    />
                  </Setting>
                  <Setting icon={Sun} tint="#ff9f0a" label="OLED brightness">
                    <Dropdown
                      label="OLED brightness"
                      placeholder="Unknown"
                      value={c.oledBrightness}
                      options={[0, 25, 50, 75, 100].map((n) => ({ value: n, label: n + "%" }))}
                      change={(oledBrightness) => patch({ oledBrightness })}
                    />
                  </Setting>
                  <Setting icon={Sparkles} tint="#bf5af2" label="OLED animation">
                    <Choice
                      label="OLED animation"
                      value={c.animation}
                      values={[0, 1, 2, 3, 4, 5]}
                      format={(n) => String(n + 1)}
                      change={(animation) => patch({ animation })}
                    />
                  </Setting>
                </>
              )}
            </>
          )}
          {tab === "Automation" && (
            <fieldset disabled={dirty}>
              <p className="caption">Rules save immediately and require Armourless to be running.</p>
              <Switch icon={Palette} label="Sync laptop lighting" on={d.rules.sync} change={(sync) => rule({ sync })} />
              <Switch
                icon={Sun}
                tint="#ff9f0a"
                label="Dim on laptop battery"
                on={d.rules.dim}
                change={(dim) => rule({ dim })}
              />
              <Switch
                icon={BatteryLow}
                tint="#ff453a"
                label="Notify at 20% battery or less"
                on={d.rules.notify}
                change={(notify) => rule({ notify })}
              />
              <Setting icon={Plug} tint="#28b659" label="On connection">
                <Dropdown
                  label="On connection"
                  value={d.rules.profile ?? -1}
                  options={[
                    { value: -1, label: "Keep current profile" },
                    ...slots.map((i) => ({ value: i, label: "Switch to profile " + (i + 1) })),
                  ]}
                  change={(profile) => rule({ profile: profile < 0 ? null : profile })}
                />
              </Setting>
            </fieldset>
          )}
          {native && (
            <p className="caption">
              Experimental device. Back up before editing.{" "}
              {mouse ? "" : "Only settings previously saved in Armourless can be recovered for write-only controls."}
            </p>
          )}
        </fieldset>
      </div>
      <div className="save-actions">
        <span role="status" className={error ? "problem" : message && !dirty ? "result" : "caption"}>
          {busy ? "Working…" : error || message || (dirty ? "Unsaved changes" : "Experimental · " + d.connection)}
        </span>
        <button className="btn small" disabled={!dirty || busy} onClick={cancel}>
          Cancel
        </button>
        <button
          className="btn small primary"
          disabled={
            !dirty ||
            busy ||
            !!m?.dpi.some((v) =>
              razer ? !Number.isInteger(v) || v < 50 || v > maximum : v < 100 || v > 42000 || v % 50 !== 0,
            )
          }
          onClick={() => save(c)}
        >
          <Save size={13} /> Save to device
        </button>
      </div>
    </>
  );
}
