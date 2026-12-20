"use client";
import { Check, Copy } from "lucide-react";
import { useState } from "react";

export function CopyHash({ value }: { value: string }) {
  const [done, setDone] = useState(false);
  return (
    <div className="mt-5 flex items-center gap-3 rounded-lg border border-line bg-bg py-2.5 pl-4 pr-2.5">
      <span className="text-[13px] font-semibold text-dim">SHA-256</span>
      <code id="sha" className="flex-1 break-all font-mono text-[13px] text-muted">{value}</code>
      <button
        type="button"
        aria-label={done ? "Copied" : "Copy checksum"}
        onClick={async () => { await navigator.clipboard.writeText(value); setDone(true); setTimeout(() => setDone(false), 1500); }}
        className={`grid h-11 w-11 flex-none place-items-center rounded-md border border-line-strong bg-surface-2 transition-colors duration-150 hover:bg-surface-3 ${done ? "text-ok" : "text-muted hover:text-fg"}`}
      >
        {done ? <Check size={15} /> : <Copy size={15} />}
      </button>
    </div>
  );
}
