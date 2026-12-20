"use client";
// The home-page demo: the laptop keys, and the real panel and indicator reacting to them.
// Visitors click a key, or press 3, 4 or 5 on their own keyboard.
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { Fan, Mic, Palette } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

type Key = "m3" | "m4" | "f4" | "f5";
const MODES = ["balanced", "turbo", "silent"] as const;
const PANEL = { balanced: "/shots/panel.png", turbo: "/shots/panel-turbo.png", silent: "/shots/panel-silent.png" };

export function KeyDemo() {
  const still = useReducedMotion();
  const [rgb, setRgb] = useState(false);
  const [panel, setPanel] = useState(true);
  const [mode, setMode] = useState(0);
  const [micOn, setMicOn] = useState(true);
  const [tile, setTile] = useState<{ src: string; alt: string; id: number } | null>(null);
  const [pressed, setPressed] = useState<Key | null>(null);
  const hideTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const tileId = useRef(0);

  const flash = useCallback((src: string, alt: string) => {
    clearTimeout(hideTimer.current);
    setTile({ src, alt, id: ++tileId.current });
    hideTimer.current = setTimeout(() => setTile(null), 1600);
  }, []);

  const press = useCallback(
    (k: Key) => {
      setPressed(k);
      setTimeout(() => setPressed((p) => (p === k ? null : p)), 140);
      if (k === "m4") setPanel((v) => !v);
      if (k === "m3") {
        flash(micOn ? "/shots/osd-mic.png" : "/shots/osd-mic-on.png", micOn ? "Microphone off" : "Microphone on");
        setMicOn(!micOn);
      }
      if (k === "f4") {
        setRgb(!rgb);
        flash("/shots/osd-lighting.png", rgb ? "Mode lighting" : "Rainbow lighting");
      }
      if (k === "f5") {
        const next = (mode + 1) % MODES.length;
        flash(`/shots/osd-${MODES[next]}.png`, `Fan mode: ${MODES[next]}`);
        setMode(next);
      }
    },
    [flash, micOn, mode, rgb],
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || e.repeat) return;
      const t = e.target as HTMLElement;
      if (t.closest("input, textarea, [contenteditable]")) return;
      const k = ({ "3": "m3", "4": "m4", "5": "f5" } as Record<string, Key>)[e.key];
      if (k) press(k);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [press]);

  useEffect(() => () => clearTimeout(hideTimer.current), []);

  const ease = [0.16, 1, 0.3, 1] as const;
  return (
    <div className="rig select-none" data-mode={MODES[mode]} data-rgb={rgb}>
      <div className="stage">
        <div className="readout">
          <p>Interactive demo</p>
          <strong aria-live="polite">{MODES[mode]}</strong>
          <button type="button" onClick={() => press("f5")}><Fan size={18} /> Switch mode <kbd>5</kbd></button>
        </div>
        <Rotor />
        <AnimatePresence>
          {panel && (
            <motion.img
              key="panel"
              src={PANEL[MODES[mode]]}
              alt="Armourless panel"
              className="preview-panel"
              initial={still ? false : { opacity: 0, x: 12 }}
              animate={{ opacity: 1, x: 0, transition: { duration: 0.25, ease } }}
              exit={{ opacity: 0, x: still ? 0 : 12, transition: { duration: 0.18 } }}
            />
          )}
        </AnimatePresence>
        <AnimatePresence>
          {tile && (
            <motion.img
              key={tile.id}
              src={tile.src}
              alt={tile.alt}
              role="status"
              className="indicator"
              initial={still ? false : { opacity: 0, scale: 0.97 }}
              animate={{ opacity: 1, scale: 1, transition: { duration: 0.2, ease } }}
              exit={{ opacity: 0, transition: { duration: 0.15 } }}
            />
          )}
        </AnimatePresence>
      </div>

      {/* Keyboard deck */}
      <div className="deck">
        <div>
          <div className="flex justify-between gap-2 sm:gap-4">
            <DemoKey k="m3" pressed={pressed} onPress={press} label="M3" hint="3" icon={<Mic size={14} />} caption="Mic" />
            <DemoKey k="m4" pressed={pressed} onPress={press} label="M4" hint="4" icon={<img src="/logo.svg" alt="" className="h-3.5 w-3.5" />} caption="Panel" />
            <DemoKey k="f4" pressed={pressed} onPress={press} label="F4" icon={<Palette size={14} />} caption="Lighting" />
            <DemoKey k="f5" pressed={pressed} onPress={press} label="F5" hint="5" icon={<Fan size={14} />} caption="Fan mode" />
          </div>
          <p className="mt-4 text-[13px] text-muted">
            Click a key, or press <kbd>3</kbd> <kbd>4</kbd> <kbd>5</kbd> on your keyboard.
          </p>
        </div>
        <dl className="hidden md:grid grid-cols-3 gap-x-6 text-[15px]" aria-live="polite">
          {([["Fan mode", MODES[mode][0].toUpperCase() + MODES[mode].slice(1)], ["Microphone", micOn ? "On" : "Off"], ["Panel", panel ? "Open" : "Hidden"]] as const).map(([k, v]) => (
            <div key={k}>
              <dt className="text-[13px] text-muted">{k}</dt>
              <dd className="mt-1 font-semibold">{v}</dd>
            </div>
          ))}
        </dl>
      </div>
    </div>
  );
}

function DemoKey({ k, label, hint, icon, caption, pressed, onPress }: { k: Key; label: string; hint?: string; icon: React.ReactNode; caption: string; pressed: Key | null; onPress: (k: Key) => void }) {
  return (
    <div className="flex flex-col items-center gap-2">
      <button
        type="button"
        onClick={() => onPress(k)}
        aria-label={`${label}: ${caption}${hint ? ` (key ${hint})` : ""}`}
        className={`key ${pressed === k ? "key-down" : ""}`}
      >
        <span className="text-muted">{icon}</span>
        {label}
      </button>
      <span className="text-[12px] text-muted">{caption}</span>
    </div>
  );
}

function Rotor() {
  return (
    <div className="rotor" aria-hidden="true">
      <svg viewBox="-220 -220 440 440">
        <defs>
          <linearGradient id="blade" x1="0" y1="0" x2="1" y2=".35">
            <stop stopColor="#05080e"/><stop offset=".35" stopColor="#23303e"/>
            <stop offset=".73" stopColor="currentColor" stopOpacity=".5"/>
            <stop offset="1" stopColor="#06080e"/>
          </linearGradient>
          <linearGradient id="hub" x2=".8" y2="1">
            <stop stopColor="#414956"/><stop offset=".47" stopColor="#131720"/><stop offset="1" stopColor="#05070a"/>
          </linearGradient>
          <path id="fin" d="M-9 -49 Q-56 -108 -18 -166 Q4 -173 26 -165 Q-37 -108 5 -48Z" />
        </defs>
        <g fill="none" stroke="currentColor">
          <circle r="210" strokeOpacity=".2"/>
          <circle r="198" strokeWidth="6" strokeDasharray="1 5.22" opacity=".56"/>
          <circle r="185" strokeWidth="2" strokeDasharray="135 59"/>
          <circle r="176" strokeWidth="7" stroke="#05070a" fill="#060a10"/>
          <circle r="171" strokeWidth="2"/>
        </g>
        <g className="spin">
          {Array.from({length: 36}, (_, i) => (
            <use key={i} href="#fin" transform={`rotate(${10*i})`} fill="url(#blade)" stroke="currentColor" strokeWidth=".8" strokeOpacity=".7"/>
          ))}
        </g>
        <circle r="60" fill="#080a10" stroke="currentColor" strokeWidth="2"/>
        <circle r="55" fill="url(#hub)" stroke="#485462"/>
        <image href="/logo.svg" x="-30" y="-30" width="60" height="60"/>
      </svg>
    </div>
  );
}
