// Bento grid: asymmetric cells of real product UI. Flat; hover changes nothing.
export function BentoGrid({ children }: { children: React.ReactNode }) {
  return <div className="grid gap-4 md:grid-cols-3">{children}</div>;
}

export function BentoCell({ title, text, children, className = "" }: { title: string; text: string; children: React.ReactNode; className?: string }) {
  return (
    <article className={`flex flex-col overflow-hidden rounded-xl border border-line bg-surface ${className}`}>
      <div className="p-6 pb-0">
        <h3 className="text-lg">{title}</h3>
        <p className="mt-1.5 text-[15px] text-muted">{text}</p>
      </div>
      <div className="mt-6 flex flex-1 items-end">{children}</div>
    </article>
  );
}
