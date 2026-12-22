import { useEffect, useId, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown, type LucideIcon } from "lucide-react";
import { Segmented, Toggle } from "./Segmented";

export function Tile({ icon: Icon, tint }: { icon: LucideIcon; tint: string }) {
  return (
    <span className="tile" style={{ background: tint }} aria-hidden>
      <Icon size={13} strokeWidth={2.3} />
    </span>
  );
}

export function Choice<T extends number | string>({
  label,
  values,
  value,
  format = String,
  change,
  disabled = false,
}: {
  label: string;
  values: T[];
  value: T | null;
  format?: (v: T) => string;
  change: (v: T) => void;
  disabled?: boolean;
}) {
  return (
    <Segmented
      label={label}
      options={values.map((v) => ({ value: v, label: format(v), hint: format(v) }))}
      value={value}
      disabled={disabled}
      onChange={change}
      onHint={() => {}}
    />
  );
}
export function Setting({
  icon,
  tint,
  label,
  children,
}: {
  icon: LucideIcon;
  tint: string;
  label: string;
  children: ReactNode;
}) {
  return (
    <div className="setting item">
      <span className="row-label">
        <Tile icon={icon} tint={tint} />
        {label}
      </span>
      {children}
    </div>
  );
}
export function Switch({
  label,
  on,
  change,
  icon,
  tint = "#5e5ce6",
}: {
  label: string;
  on: boolean;
  change: (v: boolean) => void;
  icon?: LucideIcon;
  tint?: string;
}) {
  return (
    <div className="item setting-switch">
      {icon && <Tile icon={icon} tint={tint} />}
      <Toggle label={label} hint="" on={on} onHint={() => {}} onChange={change} />
    </div>
  );
}
export function Slider({
  label,
  value,
  min = 0,
  max = 100,
  step = 1,
  change,
  disabled = false,
}: {
  label: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
  change: (n: number) => void;
  disabled?: boolean;
}) {
  return (
    <input
      type="range"
      className="glass-slider"
      aria-label={label}
      min={min}
      max={max}
      step={step}
      disabled={disabled}
      value={value}
      onChange={(e) => change(+e.target.value)}
      style={{ "--filled": ((value - min) * 100) / (max - min) + "%" } as CSSProperties}
    />
  );
}

export type Option<T> = { value: T; label: string; disabled?: boolean };
/** Glass dropdown used everywhere in the workspace instead of the native select popup. */
export function Dropdown<T extends number | string>({
  label,
  value,
  options,
  change,
  disabled = false,
  placeholder = "Choose",
}: {
  label: string;
  value: T | null;
  options: Option<T>[];
  change: (v: T) => void;
  disabled?: boolean;
  placeholder?: string;
}) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const [place, setPlace] = useState<CSSProperties>({});
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const typed = useRef({ text: "", at: 0 });
  const id = useId();
  const current = options.find((o) => o.value === value);
  const usable = options.flatMap((o, i) => (o.disabled ? [] : [i]));
  function measure() {
    const r = button.current!.getBoundingClientRect();
    if (r.bottom < 0 || r.top > innerHeight) return false;
    const height = Math.min(options.length * 29 + 10, 260);
    const below = innerHeight - r.bottom - 10;
    const up = below < height && r.top > below;
    const width = Math.max(r.width, 150);
    setPlace({
      left: Math.max(8, Math.min(r.left, innerWidth - width - 8)),
      minWidth: width,
      maxHeight: Math.max(90, up ? r.top - 14 : below),
      ...(up ? { bottom: innerHeight - r.top + 4 } : { top: r.bottom + 4 }),
    });
    return true;
  }
  function show() {
    if (!measure()) return;
    const selected = options.findIndex((o) => o.value === value && !o.disabled);
    setActive(selected >= 0 ? selected : (usable[0] ?? -1));
    setOpen(true);
  }
  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      const inside = (n: EventTarget | null) =>
        n instanceof Node && (list.current?.contains(n) || button.current?.contains(n));
      if (e.type === "scroll") {
        if (!list.current?.contains(e.target as Node) && !measure()) setOpen(false);
        return;
      }
      if (e.type === "pointerdown" && inside(e.target)) return;
      setOpen(false);
    };
    const events = ["pointerdown", "scroll", "resize", "blur"];
    events.forEach((name) => window.addEventListener(name, close, true));
    return () => events.forEach((name) => window.removeEventListener(name, close, true));
  }, [open]);
  useEffect(() => {
    if (open) list.current?.querySelector(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [open, active]);
  function choose(i: number) {
    const option = options[i];
    if (!option || option.disabled) return;
    setOpen(false);
    button.current?.focus();
    if (option.value !== value) change(option.value);
  }
  function step(by: number) {
    const at = usable.indexOf(active);
    const next = at < 0 ? (by > 0 ? usable[0] : usable.at(-1)) : usable[Math.max(0, Math.min(usable.length - 1, at + by))];
    if (next != null) setActive(next);
  }
  function key(e: KeyboardEvent) {
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) {
        e.preventDefault();
        show();
      }
      return;
    }
    if (e.key === "Tab") return setOpen(false);
    if (e.key === "ArrowDown") step(1);
    else if (e.key === "ArrowUp") step(-1);
    else if (e.key === "Home") setActive(usable[0] ?? -1);
    else if (e.key === "End") setActive(usable.at(-1) ?? -1);
    else if (e.key === "Enter" || e.key === " ") choose(active);
    else if (e.key === "Escape") setOpen(false);
    else if (e.key.length === 1) {
      const now = Date.now();
      typed.current = { text: (now - typed.current.at < 700 ? typed.current.text : "") + e.key.toLowerCase(), at: now };
      const hit = usable.find((i) => options[i].label.toLowerCase().startsWith(typed.current.text));
      if (hit != null) setActive(hit);
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }
  return (
    <>
      <button
        ref={button}
        type="button"
        role="combobox"
        className="dropdown"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        aria-activedescendant={open && active >= 0 ? id + "-" + active : undefined}
        disabled={disabled}
        onClick={() => (open ? setOpen(false) : show())}
        onKeyDown={key}
      >
        <span className={current ? undefined : "caption"}>{current?.label ?? placeholder}</span>
        <ChevronDown size={13} aria-hidden />
      </button>
      {open &&
        createPortal(
          <ul ref={list} id={id} role="listbox" aria-label={label} className="dropdown-menu" style={place}>
            {options.map((o, i) => (
              <li
                key={String(o.value)}
                id={id + "-" + i}
                data-index={i}
                role="option"
                aria-selected={o.value === value}
                aria-disabled={o.disabled || undefined}
                data-active={i === active}
                onPointerEnter={() => !o.disabled && setActive(i)}
                onPointerDown={(e) => e.preventDefault()}
                onClick={() => choose(i)}
              >
                <span>{o.label}</span>
                {o.value === value && <Check size={13} aria-hidden />}
              </li>
            ))}
          </ul>,
          document.body,
        )}
    </>
  );
}
