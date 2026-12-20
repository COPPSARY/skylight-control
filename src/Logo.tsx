/** Armourless mark: rounded shield with an open "A". Monochrome, follows text colour. */
export function Logo({ size = 18 }: { size?: number }) {
  return (
    <svg className="logo" width={size} height={size} viewBox="0 0 24 24" aria-hidden>
      <path d="M12 2.6 19.6 5.6a1 1 0 0 1 .63.98c-.2 6.1-2.9 11-7.7 14.6a.9.9 0 0 1-1.06 0C6.67 17.58 3.97 12.68 3.77 6.58a1 1 0 0 1 .63-.98Z"
        fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" />
      <path d="M8.6 15.6 12 7.6l3.4 8M9.9 12.6h4.2" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
