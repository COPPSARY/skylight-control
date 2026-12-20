// A real product screenshot, framed with a hairline border.
export function Shot({ src, alt, className = "", w, h }: { src: string; alt: string; className?: string; w: number; h: number }) {
  return <img src={src} alt={alt} width={w} height={h} loading="lazy" className={`rounded-xl border border-line-strong ${className}`} />;
}
