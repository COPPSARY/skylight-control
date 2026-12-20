"use client";
// Code block with a copy button. Plain monospace on a flat surface.
import { Check, Copy } from "lucide-react";
import { useState } from "react";

export function CodeBlock({ code, label }: { code: string; label: string }) {
  const [done, setDone] = useState(false);
  return (
    <div className="overflow-hidden rounded-lg border border-line bg-surface">
      <div className="flex items-center justify-between border-b border-line px-4 py-2 text-[13px] text-dim">
        <span>{label}</span>
        <button
          type="button"
          aria-label={done ? "Copied" : "Copy"}
          onClick={async () => { await navigator.clipboard.writeText(code); setDone(true); setTimeout(() => setDone(false), 1500); }}
          className={`grid h-11 w-11 place-items-center rounded-md transition-colors duration-150 hover:bg-surface-3 ${done ? "text-ok" : "text-muted hover:text-fg"}`}
        >
          {done ? <Check size={15} /> : <Copy size={15} />}
        </button>
      </div>
      <pre className="whitespace-pre-wrap break-all px-4 py-3.5 font-mono text-sm leading-7 text-fg"><code>{code}</code></pre>
    </div>
  );
}
