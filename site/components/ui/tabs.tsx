"use client";
// Tabs: the indicator slides to the chosen tab; the content crossfades.
import { AnimatePresence, motion } from "motion/react";
import { useId, useState } from "react";

export type Tab = { value: string; title: string; content: React.ReactNode };

export function Tabs({ tabs, label }: { tabs: Tab[]; label: string }) {
  const [active, setActive] = useState(tabs[0].value);
  const id = useId();
  const current = tabs.find((t) => t.value === active)!;
  return (
    <div>
      <div role="tablist" aria-label={label} className="inline-flex gap-1 rounded-lg border border-line bg-surface p-1"
        onKeyDown={(e) => {
          const i = tabs.findIndex((t) => t.value === active);
          const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
          if (d) {
            e.preventDefault();
            const next = tabs[(i + d + tabs.length) % tabs.length];
            setActive(next.value);
            document.getElementById(`${id}-${next.value}`)?.focus();
          }
        }}>
        {tabs.map((t) => (
          <button
            key={t.value}
            role="tab"
            id={`${id}-${t.value}`}
            aria-selected={t.value === active}
            aria-controls={`${id}-panel`}
            tabIndex={t.value === active ? 0 : -1}
            onClick={() => setActive(t.value)}
            className="relative rounded-md px-2 sm:px-4 py-2 text-[15px] font-medium text-muted transition-colors duration-150 hover:text-fg aria-selected:text-fg"
          >
            {t.value === active && (
              <motion.span layoutId={`${id}-pill`} className="absolute inset-0 rounded-md bg-surface-3" transition={{ duration: 0.2, ease: [0.16, 1, 0.3, 1] }} />
            )}
            <span className="relative">{t.title}</span>
          </button>
        ))}
      </div>
      <div id={`${id}-panel`} role="tabpanel" aria-labelledby={`${id}-${active}`} className="mt-8">
        <AnimatePresence mode="wait">
          <motion.div key={active} initial={{ opacity: 0 }} animate={{ opacity: 1, transition: { duration: 0.2 } }} exit={{ opacity: 0, transition: { duration: 0.12 } }}>
            {current.content}
          </motion.div>
        </AnimatePresence>
      </div>
    </div>
  );
}
