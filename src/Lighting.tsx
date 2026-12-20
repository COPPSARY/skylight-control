import { useEffect, useRef, useState } from "react";
import { call, type Lighting } from "./api";
import { Segmented } from "./Segmented";

export const EFFECTS = ["Static", "Breathe", "Cycle", "Rainbow"];
const SWATCHES: [string, string][] = [
  ["White", "#ffffff"], ["Red", "#ff3b30"], ["Orange", "#ff9500"], ["Yellow", "#ffcc00"], ["Green", "#34c759"],
  ["Cyan", "#32ade6"], ["Blue", "#007aff"], ["Indigo", "#5856d6"], ["Purple", "#af52de"], ["Pink", "#ff2d55"],
];
const hex = (c: number[]) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");
const rgb = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
export const DEFAULT_LIGHTING: Lighting = { effect: 0, color: [255, 255, 255], speed: 1 };

/** Small preview of the current lighting, used as the button in the Keyboard row. */
export function LightingSwatch({ l, onClick, onHint }: { l: Lighting | null; onClick: () => void; onHint: (t: string) => void }) {
  const v = l ?? DEFAULT_LIGHTING;
  const multi = v.effect >= 2;
  const name = `${EFFECTS[v.effect]}${multi ? "" : " · " + (SWATCHES.find(([, h]) => h === hex(v.color))?.[0] ?? "Custom")}`;
  return (
    <button className="swatch-btn" onClick={onClick} aria-label={`Keyboard lighting: ${name}`} onPointerEnter={() => onHint("Keyboard colour and effect")} onPointerLeave={() => onHint("")}>
      <span className={`swatch${multi ? " multi" : ""}${v.effect === 1 ? " breathe" : ""}`} style={multi ? undefined : { background: hex(v.color) }} />
      {name}
    </button>
  );
}

/** Sheet for colour and effect. Changes apply live; lighting is never sensitive. */
export function LightingSheet({ value, close, say, refresh, onHint }: { value: Lighting | null; close: () => void; say: (t: string, e?: boolean) => void; refresh: () => void; onHint: (t: string) => void }) {
  const [l, setL] = useState<Lighting>(value ?? DEFAULT_LIGHTING);
  const done = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    done.current?.focus();
    const esc = (e: KeyboardEvent) => e.key === "Escape" && close();
    addEventListener("keydown", esc);
    return () => removeEventListener("keydown", esc);
  }, [close]);
  const apply = (next: Lighting) => {
    setL(next);
    call("set_lighting", { lighting: next }).then(refresh, (e) => say(String(e), true));
  };
  const animated = l.effect !== 0;
  const coloured = l.effect <= 1;
  return (
    <div className="scrim" onClick={close}>
      <div className="sheet" role="dialog" aria-modal aria-labelledby="light-title" onClick={(e) => e.stopPropagation()}>
        <h2 id="light-title">Keyboard lighting</h2>
        <div className="sheet-field">
          <span className="row-label small">Effect</span>
          <Segmented
            label="Lighting effect"
            options={EFFECTS.map((name, i) => ({ value: i, label: name, hint: ["One steady colour.", "Fades the colour in and out.", "Moves through every colour.", "A rainbow wave across the keys."][i] }))}
            value={l.effect}
            onChange={(effect) => apply({ ...l, effect })}
            onHint={onHint}
          />
        </div>
        {coloured && (
          <div className="sheet-field">
            <span className="row-label small">Colour</span>
            <div className="swatches" role="radiogroup" aria-label="Lighting colour">
              {SWATCHES.map(([name, h]) => (
                <button key={h} role="radio" aria-checked={hex(l.color) === h} aria-label={name} title={name} className="swatch big" style={{ background: h }} onClick={() => apply({ ...l, color: rgb(h) })} />
              ))}
            </div>
          </div>
        )}
        {animated && (
          <div className="sheet-field">
            <span className="row-label small">Speed</span>
            <Segmented
              label="Lighting speed"
              options={["Slow", "Medium", "Fast"].map((name, i) => ({ value: i, label: name, hint: `${name} animation.` }))}
              value={l.speed}
              onChange={(speed) => apply({ ...l, speed })}
              onHint={onHint}
            />
          </div>
        )}
        <div className="sheet-actions">
          <button ref={done} className="btn primary" onClick={close}>Done</button>
        </div>
      </div>
    </div>
  );
}
