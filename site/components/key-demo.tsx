"use client";
// The home-page demo: the laptop keys, and the real panel and indicator reacting to them.
// Visitors click a key, or press 3, 4 or 5 on their own keyboard.
import { useCallback, useEffect, useRef, useState } from "react";

type Key = "m3" | "m4" | "f4" | "f5";
const MODES = ["balanced", "turbo", "silent"] as const;
const PANEL = { balanced: "/shots/panel.png", turbo: "/shots/panel-turbo.png", silent: "/shots/panel-silent.png" };

export function KeyDemo() {
  const [rgb, setRgb] = useState(false);
  const [panel, setPanel] = useState(true);
  const [mode, setMode] = useState(0);
  const [micOn, setMicOn] = useState(true);
  const [tile, setTile] = useState<{ src: string; alt: string; id: number } | null>(null);

  const hideTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const tileId = useRef(0);

  const flash = useCallback((src: string, alt: string) => {
    clearTimeout(hideTimer.current);
    setTile({ src, alt, id: ++tileId.current });
    hideTimer.current = setTimeout(() => setTile(null), 1600);
  }, []);

  const press = useCallback(
    (k: Key) => {
      if (k === "m4") setPanel((v) => !v);
      if (k === "m3") {
        flash(micOn ? "/shots/osd-mic.png" : "/shots/osd-mic-on.png", micOn ? "Microphone muted" : "Microphone on");
        setMicOn(!micOn);
      }
      if (k === "f4") {
        setRgb(!rgb);
        flash(rgb ? "/shots/osd-static.png" : "/shots/osd-rainbow.png", rgb ? "Static lighting" : "Rainbow lighting");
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

  return (
    <figure className="preview" aria-label="Interactive panel preview">
      <div className="preview-screen">
        {panel ? (
          <img src={PANEL[MODES[mode]]} width={888} height={1296} alt={`The panel in ${MODES[mode]} mode`} />
        ) : (
          <button className="btn-secondary" onClick={() => press("m4")}>Show panel</button>
        )}
        {tile && <img key={tile.id} className="indicator pointer-events-none" src={tile.src} alt={tile.alt} role="status" aria-label={tile.alt} />}
      </div>
      <figcaption className="mt-4 grid grid-cols-4">
        {([["m3", "M3", "Mic"], ["m4", "M4", "Panel"], ["f4", "Fn + F4", "Lighting"], ["f5", "Fn + F5", "Fan mode"]] as const).map(([id, key, label]) => (
          <button key={id} className="shortcut" onClick={() => press(id)}>
            <kbd>{key}</kbd>{label}
          </button>
        ))}
      </figcaption>
    </figure>
  );
}
