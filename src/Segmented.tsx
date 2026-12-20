import { useRef } from "react";

import type { LucideIcon } from "lucide-react";

export type Option<T> = { value: T; label: string; hint: string; icon?: LucideIcon; tint?: string };

/** Glass segmented control with a sliding thumb. Arrow keys move the selection. */
export function Segmented<T extends string | number>({
  label,
  options,
  value,
  pending,
  disabled,
  onChange,
  onHint,
}: {
  label: string;
  options: Option<T>[];
  value: T | null;
  /** Option being switched to; shows a spinner and locks the row until it finishes. */
  pending?: T;
  disabled?: boolean;
  onChange: (v: T) => void;
  onHint: (text: string) => void;
}) {
  const busy = pending !== undefined;
  const index = options.findIndex((o) => o.value === (busy ? pending : value));
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const key = (e: React.KeyboardEvent, i: number) => {
    const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const n = (i + d + options.length) % options.length;
    refs.current[n]?.focus();
    onChange(options[n].value);
  };
  return (
    <div
      className={`seg${busy ? " busy" : ""}`}
      role="radiogroup"
      aria-label={label}
      aria-disabled={disabled}
      aria-busy={busy}
      style={{ "--n": options.length, "--i": index, "--tint": options[index]?.tint } as React.CSSProperties}
      data-tinted={options[index]?.tint ? "" : undefined}
      data-dense={options.length >= 4 ? "" : undefined}
    >
      {index >= 0 && <span className="thumb" aria-hidden />}
      {options.map((o, i) => (
        <button
          key={String(o.value)}
          ref={(el) => {
            refs.current[i] = el;
          }}
          role="radio"
          aria-checked={i === index}
          tabIndex={i === index || (index < 0 && i === 0) ? 0 : -1}
          disabled={disabled || (busy && i !== index)}
          onClick={() => !busy && i !== index && onChange(o.value)}
          onKeyDown={(e) => key(e, i)}
          onPointerEnter={() => onHint(o.hint)}
          onPointerLeave={() => onHint("")}
          onFocus={() => onHint(o.hint)}
          onBlur={() => onHint("")}
        >
          {busy && i === index ? <span className="spinner" aria-hidden /> : o.icon && <o.icon size={13} strokeWidth={2.2} aria-hidden />}
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Toggle({
  label,
  hint,
  on,
  onChange,
  onHint,
}: {
  label: string;
  hint: string;
  on: boolean;
  onChange: (v: boolean) => void;
  onHint: (t: string) => void;
}) {
  return (
    <button
      className="toggle"
      role="switch"
      aria-checked={on}
      onClick={() => onChange(!on)}
      onPointerEnter={() => onHint(hint)}
      onPointerLeave={() => onHint("")}
      onFocus={() => onHint(hint)}
      onBlur={() => onHint("")}
    >
      <span className="toggle-label">{label}</span>
      <span className="track" aria-hidden>
        <span className="knob" />
      </span>
    </button>
  );
}
