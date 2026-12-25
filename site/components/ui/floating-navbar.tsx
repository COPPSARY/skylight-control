"use client";
import { Menu, X } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useState } from "react";
import { repo } from "@/lib/site";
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
  return (
    <header className="sticky top-0 z-50 border-b border-line bg-bg">
      <nav aria-label="Main" className="container-page" onKeyDown={(e) => { if (e.key === "Escape") setOpen(false); }} onClick={(e) => { if ((e.target as Element).closest("a")) setOpen(false); }}>
        <div className="flex h-16 items-center gap-2">
          <Link href="/" className="sm:mr-4 flex items-center gap-1.5 font-semibold sm:gap-2.5">
            <img src="/logo.svg" alt="" width={22} height={22} />
            Skylight Control
          </Link>
          <div className="hidden items-center gap-1 lg:flex">
            {links.map((l) => (
              <Link
                key={l.href}
                href={l.href}
                aria-current={path === l.href ? "page" : undefined}
                className="rounded-md px-3 py-1.5 text-[15px] text-muted transition-colors duration-150 hover:bg-surface-2 hover:text-fg aria-[current=page]:text-accent"
              >
                {l.label}
              </Link>
            ))}
          </div>
          <div className="ml-auto flex items-center gap-2">
            <a href={repo} aria-label="Source code on GitHub" className="btn-secondary hidden sm:flex h-11 w-11 justify-center px-0">
              <GithubIcon size={17} />
            </a>
            <Link href="/download" className="btn-primary max-sm:px-2 max-sm:text-sm">Download</Link>
            <button className="p-2.5 lg:hidden" aria-label="Toggle navigation" aria-expanded={open} onClick={() => setOpen(!open)}>
              {open ? <X size={20}/> : <Menu size={20}/>}
            </button>
          </div>
        </div>
        {open && <div className="mt-2 grid rounded-xl border border-line-strong bg-surface p-2 mb-3 max-h-[70dvh] overflow-y-auto lg:hidden">
          {links.map(({href,label}) => <Link key={href} href={href} aria-current={path === href ? "page" : undefined} className="rounded-lg px-4 py-3 hover:bg-surface-3 aria-[current=page]:text-accent">{label}</Link>)}
        </div>}
      </nav>
    </header>
  );
}
