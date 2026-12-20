"use client";
// Sticky scroll: text sections scroll on the left while the matching screenshot stays pinned
// on the right and crossfades when a new section reaches the middle of the screen.
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";

export type StickyItem = { n: string; title: string; text: string; facts?: [string, string][]; image: { src: string; alt: string; w: number; h: number } };

export function StickyScroll({ items }: { items: StickyItem[] }) {
  const [active, setActive] = useState(0);
  const refs = useRef<(HTMLElement | null)[]>([]);
  useEffect(() => {
    const io = new IntersectionObserver(
      (entries) => entries.forEach((e) => e.isIntersecting && setActive(Number((e.target as HTMLElement).dataset.i))),
      { rootMargin: "-45% 0px -45% 0px" },
    );
    refs.current.forEach((el) => el && io.observe(el));
    return () => io.disconnect();
  }, []);
  const img = items[active].image;
  return (
    <div className="grid gap-12 md:grid-cols-[5fr_6fr] md:gap-16">
      <div>
        {items.map((it, i) => (
          <section
            key={it.n}
            id={it.n}
            data-i={i}
            ref={(el) => { refs.current[i] = el; }}
            className="border-t border-line py-14 first:border-t-0 first:pt-0 md:min-h-[70vh] md:py-24"
          >
            <span className="font-mono text-sm text-dim">{it.n}</span>
            <h2 className={`mt-3 text-3xl transition-colors duration-200 ${i === active ? "text-fg" : "md:text-dim"}`}>{it.title}</h2>
            <p className="mt-4 max-w-md text-[17px] text-muted">{it.text}</p>
            {it.facts && (
              <dl className="mt-6 max-w-md border-t border-line">
                {it.facts.map(([k, v]) => (
                  <div key={k} className="flex justify-between gap-6 border-b border-line py-3 text-[15px]">
                    <dt className="text-muted">{k}</dt>
                    <dd className="text-right">{v}</dd>
                  </div>
                ))}
              </dl>
            )}
            {/* On small screens the picture sits with its text. */}
            <img src={it.image.src} alt={it.image.alt} width={it.image.w} height={it.image.h} loading="lazy" className="mt-8 w-full max-w-md rounded-xl border border-line-strong md:hidden" />
          </section>
        ))}
      </div>
      <div className="hidden md:block">
        <div className="sticky top-28 flex h-[calc(100vh-9rem)] items-center justify-center">
          <AnimatePresence mode="wait">
            <motion.img
              key={img.src}
              src={img.src}
              alt={img.alt}
              width={img.w}
              height={img.h}
              className={`max-h-full rounded-xl border border-line-strong ${img.w > img.h ? "w-full" : "w-auto"}`}
              initial={{ opacity: 0 }}
              animate={{ opacity: 1, transition: { duration: 0.2 } }}
              exit={{ opacity: 0, transition: { duration: 0.12 } }}
            />
          </AnimatePresence>
        </div>
      </div>
    </div>
  );
}
