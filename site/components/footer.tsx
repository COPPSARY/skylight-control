import Link from "next/link";
import { repo } from "@/lib/site";

const cols = [
  { title: "Product", links: [["Features", "/features"], ["Memory and disk usage", "/lightweight"], ["Safety", "/safety"], ["Compatibility", "/compatibility"], ["Download", "/download"]] },
  { title: "Project", links: [["Source code", repo], ["Releases", `${repo}/releases`], ["License", `${repo}/blob/main/LICENSE`]] },
  { title: "Help", links: [["FAQ", "/faq"], ["Code signing policy", "/code-signing"], ["Privacy policy", "/privacy"], ["Report a problem", `${repo}/issues`]] },
];

export function Footer() {
  return (
    <footer className="border-t border-line py-12 text-sm">
      <div className="container-page">
        <div className="grid gap-8 sm:grid-cols-2 lg:grid-cols-[2fr_1fr_1fr_1fr]">
          <div>
            <Link href="/" className="flex items-center gap-2.5 font-semibold"><img src="/logo.svg" alt="" width={20} height={20} />Armourless</Link>
            <p className="mt-3 max-w-xs text-muted">An open-source control panel for ASUS laptops.</p>
          </div>
          {cols.map((c) => (
            <div key={c.title}>
              <h4 className="mb-3 text-[13px] font-semibold text-dim">{c.title}</h4>
              {c.links.map(([label, href]) =>
                href.startsWith("/") ? (
                  <Link key={href} href={href} className="block py-2 text-muted transition-colors duration-150 hover:text-fg">{label}</Link>
                ) : (
                  <a key={href} href={href} className="block py-2 text-muted transition-colors duration-150 hover:text-fg">{label}</a>
                ),
              )}
            </div>
          ))}
        </div>
        <div className="mt-10 border-t border-line pt-6"><p className="max-w-4xl text-[13px] text-dim">
          Armourless is an independent open-source project, not affiliated with or endorsed by ASUSTeK Computer Inc. ASUS, ROG and TUF are trademarks of their owners and are named only to describe compatibility.
        </p></div>
      </div>
    </footer>
  );
}
