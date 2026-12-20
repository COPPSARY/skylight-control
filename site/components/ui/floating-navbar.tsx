"use client";
import { Menu, X } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { GithubIcon } from "@/components/github-icon";

const links = [
  { href: "/features", label: "Features" },
  { href: "/lightweight", label: "Lightweight" },
  { href: "/safety", label: "Safety" },
  { href: "/compatibility", label: "Compatibility" },
  { href: "/faq", label: "FAQ" },
];

export function FloatingNavbar() {
  const path = usePathname();
  const [open, setOpen] = useState(false);
  const [hidden, setHidden] = useState(false);
  const last = useRef(0);
  useEffect(() => {
    const onScroll = () => {
      const y = window.scrollY;
      setHidden(y > 120 && y > last.current);
      last.current = y;
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);
  return (
    <header
      className={`fixed inset-x-0 top-3 z-50 transition-transform duration-200 ease-[var(--ease-out-strong)] ${hidden && !open ? "-translate-y-24 focus-within:translate-y-0" : ""}`}
    >
      <nav aria-label="Main" className="container-page" onKeyDown={(e) => { if (e.key === "Escape") setOpen(false); }} onClick={(e) => { if ((e.target as Element).closest("a")) setOpen(false); }}>
        <div className="flex h-14 items-center gap-2 rounded-xl border border-line bg-bg/95 pl-4 pr-2 supports-[backdrop-filter]:bg-bg/80 supports-[backdrop-filter]:backdrop-blur-md">
          <Link href="/" className="sm:mr-4 flex items-center gap-2.5 font-semibold">
            <img src="/logo.svg" alt="" width={22} height={22} />
            Armourless
          </Link>
          <div className="hidden items-center gap-1 lg:flex">
            {links.map((l) => (
              <Link
                key={l.href}
                href={l.href}
                aria-current={path === l.href ? "page" : undefined}
                className="rounded-md px-3 py-1.5 text-[15px] text-muted transition-colors duration-150 hover:bg-surface-2 hover:text-fg aria-[current=page]:text-fg"
              >
                {l.label}
              </Link>
            ))}
          </div>
          <div className="ml-auto flex items-center gap-2">
            <a href="https://github.com/nithkidd/Armourless" aria-label="Source code on GitHub" className="btn-secondary max-sm:hidden h-9 w-9 justify-center px-0">
              <GithubIcon size={17} />
            </a>
            <Link href="/download" className="btn-primary h-9 max-sm:px-2 max-sm:text-sm">Download</Link>
            <button className="p-2 lg:hidden" aria-label="Toggle navigation" aria-expanded={open} onClick={() => setOpen(!open)}>
              {open ? <X size={20}/> : <Menu size={20}/>}
            </button>
          </div>
        </div>
        {open && <div className="mt-2 grid rounded-xl border border-line-strong bg-surface p-2 shadow-xl lg:hidden">
          {links.map(({href,label}) => <Link key={href} href={href} className="rounded-lg px-4 py-3 hover:bg-surface-3">{label}</Link>)}
        </div>}
      </nav>
    </header>
  );
}
