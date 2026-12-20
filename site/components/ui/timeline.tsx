"use client";
// Timeline: a 1px line fills as the reader scrolls past each entry.
import { motion, useScroll, useTransform } from "motion/react";
import { useRef } from "react";

export type Entry = { title: string; date: string; content: React.ReactNode };

export function Timeline({ entries }: { entries: Entry[] }) {
  const ref = useRef<HTMLDivElement>(null);
  const { scrollYProgress } = useScroll({ target: ref, offset: ["start 70%", "end 50%"] });
  const height = useTransform(scrollYProgress, [0, 1], ["0%", "100%"]);
  return (
    <div ref={ref} className="relative pl-8">
      <div className="absolute bottom-0 left-[5px] top-2 w-px bg-line" aria-hidden />
      <motion.div style={{ height }} className="absolute left-[5px] top-2 w-px bg-fg" aria-hidden />
      {entries.map((e) => (
        <article key={e.title} className="relative pb-12 last:pb-0">
          <span className="absolute -left-8 top-2 h-[11px] w-[11px] rounded-full border border-line-strong bg-bg" aria-hidden />
          <div className="flex flex-wrap items-baseline gap-x-4">
            <h3 className="text-2xl">{e.title}</h3>
            <span className="text-sm text-dim">{e.date}</span>
          </div>
          <div className="mt-4">{e.content}</div>
        </article>
      ))}
    </div>
  );
}
