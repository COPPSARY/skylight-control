"use client";

import { Check, ChevronDown, Laptop, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { supportedDevice } from "@/lib/site";

const families = [
  ["ROG Zephyrus", ["G14", "G16", "M16"]],
  ["ROG Strix", ["G16", "G18", "SCAR 16", "SCAR 18"]],
  ["ROG Flow", ["X13", "X16", "Z13"]],
  ["TUF Gaming", ["A15", "A16", "F15", "F16"]],
] as const;

const models = [
  { family: "Confirmed", value: supportedDevice, label: supportedDevice },
  ...families.flatMap(([family, names]) => names.map(name => ({
    family,
    value: `${family} ${name}`,
    label: `${family} ${name}${name === "M16" ? " (other models)" : ""}`,
  }))),
];
const other = { family: "", value: "other", label: "My laptop isn’t listed" };
const allModels = [...models, other];
const normalize = (text: string) => text.toLowerCase().replace(/[^a-z0-9]/g, "");

export function ModelPicker({ value, onChange }: { value: string; onChange: (next: string) => void }) {
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [above, setAbove] = useState(false);
  const [height, setHeight] = useState(352);
  const options = [...models.filter(m => normalize(m.value).includes(normalize(query))), other];
  const selected = allModels.find(m => m.value === value);

  function show() {
    setQuery("");
    setActive(Math.max(0, allModels.findIndex(m => m.value === value)));
    setOpen(true);
  }

  function choose(next: string) {
    onChange(next);
    setOpen(false);
  }

  useEffect(() => {
    if (!open) return;
    function position() {
      const rect = field.current!.getBoundingClientRect();
      const viewport = window.visualViewport;
      const offset = viewport?.offsetTop ?? 0;
      const below = (viewport?.height ?? innerHeight) + offset - rect.bottom - 16;
      const above = rect.top - offset - 88;
      setAbove(below < 260 && above > below);
      setHeight(Math.max(110, Math.min(352, below < 260 ? Math.max(above, below) : below)));
    }
    position();
    window.addEventListener("scroll", position);
    window.addEventListener("resize", position);
    window.visualViewport?.addEventListener("resize", position);
    return () => {
      window.removeEventListener("scroll", position);
      window.removeEventListener("resize", position);
      window.visualViewport?.removeEventListener("resize", position);
    };
  }, [open]);

  useEffect(() => {
    const menu = list.current;
    const row = menu?.querySelector<HTMLElement>(`#model-${active}`);
    if (!menu || !row) return;
    if (active === 0) menu.scrollTop = 0;
    else if (row.offsetTop < menu.scrollTop) menu.scrollTop = row.offsetTop;
    else if (row.offsetTop + row.offsetHeight > menu.scrollTop + menu.clientHeight)
      menu.scrollTop = row.offsetTop + row.offsetHeight - menu.clientHeight;
  }, [open, active, query, height]);

  const Icon = open ? Search : Laptop;
  return (
    <div onBlur={event => {
      if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false);
    }}>
      <label htmlFor="laptop" className="block font-medium">Laptop model</label>
      <div className="relative mt-2">
        <div className="flex items-center rounded-lg border border-line-strong bg-surface pl-4 hover:border-dim focus-within:border-accent focus-within:hover:border-accent">
          <label htmlFor="laptop" className="flex h-12 cursor-text items-center">
            <Icon size={19} aria-hidden className={open ? "text-accent" : "text-muted"} />
          </label>
          <input ref={field} id="laptop" role="combobox" autoComplete="off" spellCheck={false}
            aria-expanded={open} aria-controls="models" aria-autocomplete="list"
            aria-activedescendant={open ? `model-${active}` : undefined}
            className="h-12 min-w-0 flex-1 px-3 text-base placeholder:text-muted focus-visible:outline-none"
            placeholder={open ? "Search by model or code" : "Choose your laptop"}
            value={open ? query : selected?.label ?? ""}
            onClick={() => { if (!open) show(); }}
            onFocus={event => event.target.select()}
            onChange={event => { setQuery(event.target.value); setActive(0); setOpen(true); }}
            onKeyDown={event => {
              if (event.nativeEvent.isComposing) return;
              if (event.key === "Escape" && open) {
                event.preventDefault();
                setOpen(false);
              } else if (event.key === "Enter") {
                event.preventDefault();
                if (open) choose(options[active].value);
                else show();
              } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                event.preventDefault();
                if (!open) show();
                else setActive((active + (event.key === "ArrowDown" ? 1 : -1) + options.length) % options.length);
              }
            }}
          />
          <button type="button" tabIndex={-1} aria-label={open ? "Close models" : "Show models"}
            className="grid size-12 cursor-pointer place-items-center text-muted hover:text-fg"
            onMouseDown={event => event.preventDefault()}
            onClick={() => { field.current?.focus(); if (open) setOpen(false); else show(); }}>
            <ChevronDown size={18} className={open ? "rotate-180 text-accent" : ""} />
          </button>
        </div>
        <div ref={list} id="models" role="listbox" aria-label="Laptop models" hidden={!open} tabIndex={-1}
          style={{ maxHeight: height }}
          className={`absolute inset-x-0 z-20 overflow-y-auto overscroll-contain rounded-lg border border-line-strong bg-surface p-1.5 [scrollbar-width:thin] ${above ? "bottom-full mb-2" : "top-full mt-2"}`}
          onMouseDown={event => event.preventDefault()}>
          {options.length === 1 && <p className="px-3 py-4 text-sm text-muted">No matching models</p>}
          {options.map((item, index) => (
            <div role="presentation" key={item.value}>
              {item.family && item.family !== options[index - 1]?.family && (
                <div aria-hidden className="flex items-center justify-between px-3 pt-3 pb-1 text-xs font-semibold text-muted">
                  {item.family}
                  {item.value !== supportedDevice && <span className="font-normal text-dim">Unverified</span>}
                </div>
              )}
              <div id={`model-${index}`} role="option" aria-selected={value === item.value}
                aria-label={item === other ? item.label : `${item.label}, ${item.value === supportedDevice ? "confirmed" : "unverified"}`}
                onMouseMove={() => setActive(index)}
                onClick={() => choose(item.value)}
                className={`flex min-h-11 cursor-pointer items-center justify-between gap-2 rounded-md px-3 py-2 text-[15px] hover:bg-surface-3 ${index === active ? "bg-surface-3" : ""} ${value === item.value || item.value === supportedDevice ? "text-accent" : ""} ${item === other ? "mt-1 border-t border-line text-muted" : ""}`}>
                {item.label}
                {value === item.value && <Check size={17} aria-hidden />}
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
