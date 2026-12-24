/** Le signe de l'appli : trois notions, l'une après l'autre, en montant. */
export const Mark = ({ className }: { className?: string }) => (
  <svg viewBox="0 0 32 32" fill="none" aria-hidden className={className}>
    <path d="M7 25 16 16 25 7" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" opacity="0.45" />
    <circle cx="7" cy="25" r="4" fill="currentColor" />
    <circle cx="16" cy="16" r="4" fill="currentColor" />
    <circle cx="25" cy="7" r="4" fill="currentColor" />
  </svg>
);
