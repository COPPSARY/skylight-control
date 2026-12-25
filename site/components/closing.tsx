import Link from "next/link";
import { Download, ArrowRight } from "lucide-react";
import { release } from "@/lib/site";

export function Closing() {
  return (
    <section className="border-t border-line py-24 text-center">
      <div className="container-page">
        <h2 className="text-4xl">Skylight Control for Windows</h2>
        <div className="mt-8 flex flex-wrap items-center justify-center gap-5">
          <Link href="/download" className="btn-primary h-12 px-6 text-base"><Download size={18} /> Download for Windows</Link>
          <Link href="/download#install" className="link">Installation guide <ArrowRight size={16} /></Link>
        </div>
        <p className="mt-4 text-[13px] text-dim">{release.size} · Free · GPL-3.0-only</p>
      </div>
    </section>
  );
}
