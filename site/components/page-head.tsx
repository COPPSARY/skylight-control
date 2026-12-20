export function PageHead({ title, lead, children }: { title: string; lead?: string; children?: React.ReactNode }) {
  return (
    <header className="container-page border-b border-line pb-12 pt-16 md:pt-20">
      <h1 className="max-w-3xl text-5xl md:text-6xl">{title}</h1>
      {lead && <p className="mt-5 max-w-2xl text-xl text-muted">{lead}</p>}
      {children}
    </header>
  );
}
