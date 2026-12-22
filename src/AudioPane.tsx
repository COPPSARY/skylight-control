import { useState, useCallback, useEffect, useRef } from "react";
import { Headphones, Mic, Volume2, VolumeX, AudioLines, BookOpen, Bluetooth, ExternalLink, MicOff, ChevronRight } from "lucide-react";
import { native, call } from "./api";
import { Setting, Switch, Tile } from "./WorkspaceControls";
import { Q45Pane } from "./Q45Pane";

type Endpoint = {
  id: string;
  name: string;
  input: boolean;
  volume: number;
  muted: boolean;
  stereo: [number, number] | null;
};
export type AudioDevice = {
  id: string;
  kind: "hammerhead" | "q45" | "audio";
  model: string;
  connection: string;
  battery: number | null;
  endpoints: Endpoint[];
};
type Control = "volume" | "muted" | "left" | "right";
const preview: AudioDevice[] = (["hammerhead", "q45"] as const).map((kind, i) => ({
  id: kind,
  kind,
  model: i ? "soundcore Space Q45" : "Hammerhead HyperSpeed",
  connection: "Bluetooth",
  battery: i ? 60 : 90,
  endpoints: [
    { id: kind + "-out", name: "Headphones", volume: 46, muted: false, input: false, stereo: [46, 46] },
    { id: kind + "-in", name: "Headset microphone", volume: 72, muted: false, input: true, stereo: null },
  ],
}));

export function useAudio() {
  const [audio, set] = useState<AudioDevice[]>([]);
  const [audioError, fail] = useState("");
  const serial = useRef(0);
  const refreshAudio = useCallback(async () => {
    const n = ++serial.current;
    try {
      const items = native ? await call<AudioDevice[]>("list_audio") : structuredClone(preview);
      if (serial.current === n) {
        set(Array.isArray(items) ? items : []);
        fail("");
      }
    } catch (e) {
      if (serial.current === n) fail(String(e));
    }
  }, []);
  useEffect(() => {
    void refreshAudio();
    const timer = native
      ? window.setInterval(() => {
          if (!document.hidden) void refreshAudio();
        }, 7500)
      : undefined;
    const visible = () => {
      if (!document.hidden) void refreshAudio();
    };
    document.addEventListener("visibilitychange", visible);
    return () => {
      serial.current++;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [refreshAudio]);
  async function apply(ep: Endpoint, control: Control, value: number) {
    let result: Endpoint;
    if (native) result = await call<Endpoint>("set_audio", { id: ep.id, control, value });
    else {
      result = preview.flatMap((d) => d.endpoints).find((e) => e.id === ep.id)!;
      if (control === "muted") result.muted = !!value;
      else if (control === "volume") {
        result.volume = value;
        if (result.stereo) result.stereo = [value, value];
      } else if (result.stereo) {
        result.stereo[control === "left" ? 0 : 1] = value;
        result.volume = Math.max(...result.stereo);
      }
      result = structuredClone(result);
    }
    serial.current++;
    set((devices) => devices.map((d) => ({ ...d, endpoints: d.endpoints.map((e) => (e.id === ep.id ? result : e)) })));
  }
  return { audio, audioError, refreshAudio, apply };
}

const gestures = [
  ["Single tap", "Play or pause, answer or end a call"],
  ["Hold 2 seconds", "Switch ANC and Quick Attention, or reject a call"],
  ["Double tap", "Next track, or switch calls"],
  ["Double tap and hold 2 seconds", "Left lowers volume, right raises it"],
  ["Triple tap", "Switch Bluetooth and USB-C dongle"],
  ["Triple tap and hold 2 seconds", "Toggle Gaming Mode over Bluetooth"],
  ["Hold 4 seconds", "Enter Bluetooth pairing mode"],
];
function Open({ page, label }: { page: string; label: string }) {
  const [error, fail] = useState("");
  return (
    <>
      <button
        className="link"
        onClick={() => {
          if (!native) {
            fail("Available in the Windows app");
            return;
          }
          call("open_support", { page }).catch((e) => fail(String(e)));
        }}
      >
        <ExternalLink size={12} />
        {label}
      </button>
      {error && <small>{error}</small>}
    </>
  );
}
function Level({ label, value, commit }: { label: string; value: number; commit: (v: number) => void }) {
  const [draft, edit] = useState<number>();
  const v = draft ?? value;
  const save = () => {
    if (draft !== undefined && draft !== value) commit(draft);
    edit(undefined);
  };
  return (
    <div className="level">
      <input
        className="glass-slider"
        aria-label={label}
        type="range"
        min={0}
        max={100}
        value={v}
        style={{ "--filled": v + "%" } as React.CSSProperties}
        onChange={(e) => edit(+e.target.value)}
        onPointerUp={save}
        onKeyUp={save}
        onBlur={save}
        onPointerCancel={() => edit(undefined)}
      />
      <span>{v}%</span>
    </div>
  );
}
export function AudioPane({ device: d, apply }: { device: AudioDevice; apply: ReturnType<typeof useAudio>["apply"] }) {
  const razer = d.kind === "hammerhead";
  const tabs = razer
    ? ["Audio", "Touch controls", "Razer Audio"]
    : d.kind === "q45"
      ? ["Audio", "Noise control", "Equalizer", "Buttons", "Power & more"]
      : ["Audio"];
  const [tab, select] = useState(tabs[0]);
  const [opened, mark] = useState(false);
  const [busy, working] = useState(false);
  const [error, fail] = useState("");
  async function set(ep: Endpoint, control: Control, value: number) {
    fail("");
    working(true);
    try {
      await apply(ep, control, value);
    } catch (e) {
      fail(String(e));
    } finally {
      working(false);
    }
  }
  return (
    <>
      <div className="workspace-tabs" role="group" aria-label="Device controls">
        {tabs.map((t) => (
          <button
            key={t}
            aria-pressed={tab === t}
            onClick={() => {
              select(t);
              if (t !== "Audio") mark(true);
            }}
          >
            {t}
          </button>
        ))}
      </div>
      {tab === "Audio" ? (
        <>
          <div className="details-scroll audio-pane">
            {d.endpoints.map((ep) => (
              <fieldset key={ep.id} disabled={busy}>
                <div className="audio-label" title={ep.name}>
                  <Tile icon={ep.input ? Mic : Headphones} tint={ep.input ? "#ff9f0a" : "#0a84ff"} />
                  <strong>{ep.input ? "Microphone" : "Playback"}</strong>
                  <span className="caption">{ep.name}</span>
                </div>
                <Setting label={ep.input ? "Input level" : "Volume"} icon={ep.input ? AudioLines : Volume2} tint="#5e5ce6">
                  <Level
                    label={ep.input ? "Microphone level" : "Playback volume"}
                    value={ep.volume}
                    commit={(v) => set(ep, "volume", v)}
                  />
                </Setting>
                <Switch
                  icon={ep.input ? MicOff : VolumeX}
                  tint={ep.muted ? "#ff453a" : "#636366"}
                  label={ep.input ? "Mute microphone" : "Mute playback"}
                  on={ep.muted}
                  change={(v) => set(ep, "muted", Number(v))}
                />
                {ep.stereo && (
                  <details className="disclosure">
                    <summary className="caption">
                      <ChevronRight size={13} aria-hidden /> Stereo balance
                    </summary>
                    {ep.stereo.map((v, i) => (
                      <Setting key={i} label={i ? "Right" : "Left"} icon={Headphones} tint="#32ade6">
                        <Level
                          label={i ? "Right channel" : "Left channel"}
                          value={v}
                          commit={(n) => set(ep, i ? "right" : "left", n)}
                        />
                      </Setting>
                    ))}
                  </details>
                )}
              </fieldset>
            ))}
            {error && (
              <p role="alert" className="problem">
                {error}
              </p>
            )}
          </div>
          <div className="save-actions">
            <span className="caption" role="status">
              {busy ? "Updating…" : native ? "Changes apply immediately in Windows." : "Preview only · No hardware changes"}
            </span>
            <Open page="sound" label="Sound" />
            <Open page="bluetooth" label="Bluetooth" />
          </div>
        </>
      ) : razer ? (
        <div className="details-scroll audio-pane">
          {tab === "Touch controls" ? (
            <>
              <div className="audio-label">
                <Tile icon={Bluetooth} tint="#0a84ff" />
                <strong>Default Bluetooth gestures</strong>
                <span className="caption">PlayStation · RZ12-038203</span>
              </div>
              {gestures.map(([key, text]) => (
                <div className="item gesture" key={key}>
                  <strong>{key}</strong>
                  <span>{text}</span>
                </div>
              ))}
            </>
          ) : (
            <>
              <div className="audio-label">
                <Tile icon={BookOpen} tint="#30b959" />
                <strong>Hammerhead HyperSpeed for PlayStation</strong>
              </div>
              <div className="group-body">
                <p>Pair the earbuds with your phone and open Razer Audio for these earbud settings.</p>
                {[
                  "Equalizer presets and custom EQ",
                  "Active noise cancellation and Quick Attention",
                  "Chroma lighting and touch gestures",
                  "Do Not Disturb and Gaming Mode",
                ].map((text) => (
                  <div className="item" key={text}>
                    {text}
                  </div>
                ))}
              </div>
              <p className="caption">
                Windows exposes audio levels and mute. Armourless cannot read or write these earbud settings over Bluetooth.
              </p>
              <div className="profile-bar">
                <Open page="razer" label="PlayStation edition guide" />
              </div>
            </>
          )}
        </div>
      ) : null}
      {opened && d.kind === "q45" && (
        <div style={{ display: tab === "Audio" ? "none" : "contents" }}>
          <Q45Pane tab={tab} id={d.id} />
        </div>
      )}
    </>
  );
}
