export function Facts({ rows, className = "" }: { rows: [string, React.ReactNode][]; className?: string }) {
  return (
    <dl className={`border-t border-line ${className}`}>
      {rows.map(([k, v]) => (
        <div key={k} className="flex justify-between gap-6 border-b border-line py-3.5 text-[15px]">
          <dt className="text-muted">{k}</dt>
          <dd className="text-right">{v}</dd>
        </div>
      ))}
    </dl>
  );
}
