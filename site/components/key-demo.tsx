"use client";
// The home-page demo: the laptop keys, and the real panel and indicator reacting to them.
// Visitors click a key, or press 3, 4 or 5 on their own keyboard.
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { BatteryMedium, Fan, Mic, Palette, Volume2, Wifi } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

type Key = "m3" | "m4" | "f4" | "f5";
const MODES = ["balanced", "turbo", "silent"] as const;
const PANEL = { balanced: "/shots/panel.png", turbo: "/shots/panel-turbo.png", silent: "/shots/panel-silent.png" };

export function KeyDemo() {
  const still = useReducedMotion();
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
      if (k === "m3")
        setMicOn((on) => {
          flash(on ? "/shots/osd-mic.png" : "/shots/osd-mic-on.png", on ? "Microphone off" : "Microphone on");
          return !on;
        });
      if (k === "f4") flash("/shots/osd-lighting.png", "Keyboard lighting: Rainbow");
      if (k === "f5")
        setMode((m) => {
          const next = (m + 1) % MODES.length;
          flash(`/shots/osd-${MODES[next]}.png`, `Fan mode: ${MODES[next]}`);
          return next;
        });
    },
    [flash],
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
    <div className="select-none">
      {/* Screen */}
      <div className="relative aspect-[16/10] overflow-hidden md:aspect-[21/10] rounded-t-xl border border-line-strong bg-[#171a22]">
        <div className="absolute inset-x-0 bottom-0 flex h-[7.5%] items-center justify-end gap-3 border-t border-[#262a36] bg-[#12141b] pr-[2%] text-[#a3a3ab] max-sm:hidden">
          <img src="/logo.svg" alt="" className="h-[42%]" />
          <Wifi size={14} aria-hidden />
          <Volume2 size={14} aria-hidden />
          <BatteryMedium size={16} aria-hidden />
          <span className="tnum text-right text-[11px] leading-tight text-[#c8c8ce]">19:42<br />20/12/2026</span>
        </div>
        <AnimatePresence>
          {panel && (
            <motion.img
              key="panel"
              src={PANEL[MODES[mode]]}
              alt="Armourless panel"
              className="absolute bottom-[10%] right-[2%] w-[34%] rounded-lg border border-[#3a3d48] md:w-[25%]"
              initial={still ? false : { opacity: 0, x: 12 }}
              animate={{ opacity: 1, x: 0, transition: { duration: 0.25, ease } }}
              exit={{ opacity: 0, x: 12, transition: { duration: 0.18 } }}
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
              className="absolute left-[38%] top-[46%] w-[17%] md:left-[40%] md:w-[13%] -translate-x-1/2 -translate-y-1/2 rounded-[22%]"
              initial={still ? false : { opacity: 0, scale: 0.97 }}
              animate={{ opacity: 1, scale: 1, transition: { duration: 0.2, ease } }}
              exit={{ opacity: 0, transition: { duration: 0.15 } }}
            />
          )}
        </AnimatePresence>
      </div>

      {/* Keyboard deck */}
      <div className="flex flex-wrap items-center justify-between gap-x-10 gap-y-6 rounded-b-xl border border-t-0 border-line-strong bg-surface px-5 py-6 sm:px-8">
        <div>
          <div className="flex flex-wrap items-end gap-2 sm:gap-3">
            <DemoKey k="m3" pressed={pressed} onPress={press} label="M3" hint="3" icon={<Mic size={14} />} caption="Mic" />
            <DemoKey k="m4" pressed={pressed} onPress={press} label="M4" hint="4" icon={<img src="/logo.svg" alt="" className="h-3.5 w-3.5" />} caption="Panel" />
            <DemoKey k="f4" pressed={pressed} onPress={press} label="F4" icon={<Palette size={14} />} caption="Lighting" />
            <DemoKey k="f5" pressed={pressed} onPress={press} label="F5" hint="5" icon={<Fan size={14} />} caption="Fan mode" />
          </div>
          <p className="mt-4 text-[13px] text-dim">
            Click a key, or press <kbd>3</kbd> <kbd>4</kbd> <kbd>5</kbd> on your keyboard.
          </p>
        </div>
        <dl className="grid grid-cols-3 gap-x-8 text-[15px]" aria-live="polite">
          {([["Fan mode", MODES[mode][0].toUpperCase() + MODES[mode].slice(1)], ["Microphone", micOn ? "On" : "Off"], ["Panel", panel ? "Open" : "Hidden"]] as const).map(([k, v]) => (
            <div key={k}>
              <dt className="text-[13px] text-dim">{k}</dt>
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
      <span className="text-[12px] text-dim">{caption}</span>
    </div>
  );
}
