import { useEffect, useState } from "react";
import {
  AudioLines,
  Headphones,
  Wind,
  Mic,
  Volume2,
  Timer,
  BatteryLow,
  MousePointer2,
  Bluetooth,
  AudioWaveform,
  RefreshCw,
  Save,
  Shield,
  Repeat2,
} from "lucide-react";
import { Choice, Switch, Setting, Slider } from "./WorkspaceControls";
import { call, native } from "./api";

type Config = {
  mode: number;
  strength: number;
  adaptive: boolean;
  wind: boolean;
  talk: boolean;
  transparency: number;
  bass: boolean;
  cycle: number;
  sleep: number;
  limit: boolean;
  db: number;
  refresh: number;
  voice: boolean;
  alert: boolean;
  dual: boolean;
  ldac: boolean;
  eq: number[];
  preset: number;
  hearId: boolean;
};
type State = { firmware: string; level: number; config: Config };
let demo: State = {
  firmware: "02.34",
  level: 3,
  config: {
    mode: 0,
    strength: 5,
    adaptive: true,
    wind: false,
    talk: true,
    transparency: 5,
    bass: true,
    cycle: 7,
    sleep: 1,
    limit: false,
    db: 90,
    refresh: 0,
    voice: true,
    alert: true,
    dual: false,
    ldac: false,
    eq: [30, 20, -10, -10, 10, 30, 40, 50],
    preset: 17,
    hearId: true,
  },
};
const modes = ["ANC", "Transparency", "Normal"];
const bands = ["100", "200", "400", "800", "1.6k", "3.2k", "6.4k", "12.8k"];
const custom = 0xfefe;
export function Q45Pane({ id, tab }: { id: string; tab: string }) {
  const [state, set] = useState<State>();
  const [draft, edit] = useState<Config>();
  const [busy, working] = useState(true);
  const [error, fail] = useState("");
  const [message, say] = useState("");
  const [revision, reload] = useState(0);
  useEffect(() => {
    let current = true;
    working(true);
    fail("");
    say("");
    (native ? call<State>("read_q45", { id }) : Promise.resolve(structuredClone(demo)))
      .then((s) => {
        if (current) {
          set(s);
          edit(s.config);
        }
      })
      .catch((e) => {
        if (current) fail(String(e));
      })
      .finally(() => {
        if (current) working(false);
      });
    return () => {
      current = false;
    };
  }, [id, revision]);
  if (!state || !draft)
    return (
      <div className="no-items" role="status">
        {busy ? "Reading Space Q45…" : error}
        {!busy && (
          <button className="btn small" onClick={() => reload((n) => n + 1)}>
            Retry
          </button>
        )}
      </div>
    );
  const c = draft;
  const base = state.config;
  const dirty = JSON.stringify(c) !== JSON.stringify(base);
  function patch(value: Partial<Config>) {
    edit({ ...c, ...value });
    say("");
    fail("");
  }
  const warn =
    c.ldac !== base.ldac
      ? "LDAC may restart the headset. Save it separately."
      : c.dual !== base.dual
        ? "Changing multipoint may disconnect another device."
        : base.hearId && !c.hearId
          ? "Applying EQ turns off HearID."
          : "";
  const [minimum, maximum] = [1, 5];
  async function save() {
    working(true);
    fail("");
    say("");
    try {
      const result = native
        ? await call<State>("apply_q45", { id, config: c, base, confirmed: true })
        : (demo = { ...demo, config: structuredClone(c) });
      set(result);
      edit(result.config);
      say(native ? "Verified on headset" : "Saved in preview");
    } catch (e) {
      fail(String(e));
    } finally {
      working(false);
    }
  }
  function eq(values: number[], preset = custom) {
    patch({ preset, eq: values, hearId: false });
  }
  return (
    <>
      <div className="details-scroll audio-pane">
        <fieldset disabled={busy}>
          {tab === "Noise control" ? (
            <>
              <Setting icon={Headphones} tint="#0a84ff" label="Ambient sound">
                <Choice
                  label="Ambient sound"
                  values={[0, 1, 2]}
                  format={(v) => modes[v]}
                  value={c.mode}
                  change={(mode) => patch({ mode })}
                />
              </Setting>
              {c.mode === 0 && (
                <>
                  <Setting icon={AudioLines} tint="#5e5ce6" label="Noise cancellation">
                    <Choice
                      label="Noise cancellation"
                      values={["Adaptive", "Manual"]}
                      value={c.adaptive ? "Adaptive" : "Manual"}
                      change={(v) => patch({ adaptive: v === "Adaptive" })}
                    />
                  </Setting>
                  {!c.adaptive && (
                    <Setting icon={AudioWaveform} tint="#32ade6" label="ANC strength">
                      <Choice
                        label="ANC strength"
                        values={[1, 2, 3, 4, 5]}
                        value={c.strength}
                        change={(strength) => patch({ strength })}
                      />
                    </Setting>
                  )}
                </>
              )}
              {c.mode === 1 && (
                <>
                  <Setting icon={Mic} tint="#30b959" label="Transparency">
                    <Choice
                      label="Transparency mode"
                      values={["Talk", "Manual"]}
                      value={c.talk ? "Talk" : "Manual"}
                      change={(v) => patch({ talk: v === "Talk" })}
                    />
                  </Setting>
                  {!c.talk && (
                    <Setting icon={AudioWaveform} tint="#32ade6" label="Transparency level">
                      <Choice
                        label="Transparency level"
                        values={[minimum, 2, 3, 4, maximum]}
                        value={c.transparency}
                        change={(transparency) => patch({ transparency })}
                      />
                    </Setting>
                  )}
                </>
              )}
              <Switch
                label="Wind noise reduction"
                icon={Wind}
                tint="#32ade6"
                on={c.wind}
                change={(wind) => patch({ wind })}
              />
            </>
          ) : tab === "Buttons" ? (
            <>
              <Switch
                label="Double-press NC to toggle BassUp"
                icon={MousePointer2}
                on={c.bass}
                change={(bass) => patch({ bass })}
              />
              <div className="audio-label">
                <strong>NC button cycle</strong>
                <span className="caption">Select at least two modes</span>
              </div>
              {modes.map((m, i) => (
                <Switch
                  key={m}
                  label={m}
                  icon={Repeat2}
                  tint="#0a84ff"
                  on={!!(c.cycle & (1 << i))}
                  change={() => {
                    const cycle = c.cycle ^ (1 << i);
                    if ([3, 5, 6, 7].includes(cycle)) patch({ cycle });
                    else fail("Keep at least two modes in the cycle.");
                  }}
                />
              ))}
            </>
          ) : tab === "Equalizer" ? (
            <>
              <div className="profile-bar">
                <strong>
                  {c.hearId
                    ? "HearID"
                    : c.preset === custom
                      ? "Custom EQ"
                      : c.preset === 0
                        ? "Signature"
                        : "Headset preset " + c.preset}
                </strong>
                <span className="spacer" />
                <button className="btn small" onClick={() => eq(Array(8).fill(0), 0)}>
                  Signature
                </button>
                <button className="btn small" onClick={() => eq(Array(8).fill(0))}>
                  Flat
                </button>
              </div>
              <div className="eq-grid">
                {c.eq.map((v, i) => (
                  <div key={i}>
                    <span>{Number((v / 10).toFixed(1))} dB</span>
                    <Slider
                      label={bands[i] + " Hz"}
                      value={v}
                      min={-60}
                      max={60}
                      step={5}
                      change={(n) => eq(c.eq.map((x, j) => (j === i ? n : x)))}
                    />
                    <strong>{bands[i]} Hz</strong>
                  </div>
                ))}
              </div>
            </>
          ) : (
            <>
              <Setting icon={Timer} tint="#5e5ce6" label="Auto power off">
                <Choice
                  label="Auto power off"
                  values={[0, 1, 2, 3, 4]}
                  format={(n) => (n ? n * 30 + " min" : "Off")}
                  value={c.sleep}
                  change={(sleep) => patch({ sleep })}
                />
              </Setting>
              <Switch
                icon={Shield}
                tint="#30b959"
                label="Limit high volume"
                on={c.limit}
                change={(limit) => patch({ limit })}
              />
              {c.limit && (
                <Setting icon={Volume2} tint="#32ade6" label="Volume limit">
                  <Choice
                    label="Volume limit"
                    values={[75, 80, 85, 90, 95, 100]}
                    format={(v) => v + " dB"}
                    value={c.db}
                    change={(db) => patch({ db })}
                  />
                </Setting>
              )}
              <Setting icon={RefreshCw} tint="#0a84ff" label="Level updates">
                <Choice
                  label="Level updates"
                  values={[0, 1, 2]}
                  format={(v) => ["Live", "10 sec", "1 min"][v]}
                  value={c.refresh}
                  change={(refresh) => patch({ refresh })}
                />
              </Setting>
              <Switch icon={Volume2} label="Voice prompts" on={c.voice} change={(voice) => patch({ voice })} />
              <Switch
                icon={BatteryLow}
                tint="#ff9f0a"
                label="Low battery alert"
                on={c.alert}
                change={(alert) => patch({ alert })}
              />
              <Switch
                icon={Bluetooth}
                tint="#0a84ff"
                label="Dual connections"
                on={c.dual}
                change={(dual) => (dual && c.ldac ? fail("Turn off LDAC and save first.") : patch({ dual }))}
              />
              <Switch
                icon={AudioWaveform}
                label="LDAC on headset"
                on={c.ldac}
                change={(ldac) => (ldac && c.dual ? fail("Turn off dual connections and save first.") : patch({ ldac }))}
              />
              <p className="caption">LDAC also needs a compatible audio source.</p>
            </>
          )}
        </fieldset>
      </div>
      <div className="save-actions">
        <span role="status" className={error ? "problem" : "caption"}>
          {error ||
            (busy
              ? "Checking headset…"
              : warn ||
                message ||
                (dirty ? "Unsaved changes" : "Experimental · " + state.firmware + " · Battery " + state.level + "/5"))}
        </span>
        <button
          className="btn small"
          disabled={busy || !dirty}
          onClick={() => {
            edit(base);
            say("");
            fail("");
          }}
        >
          Cancel
        </button>
        <button className="btn small primary" disabled={busy || !dirty} onClick={save}>
          <Save size={13} />
          {warn ? "Confirm and save" : "Save to device"}
        </button>
      </div>
    </>
  );
}
