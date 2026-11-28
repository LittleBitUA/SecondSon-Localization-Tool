export function LogoMark({ size = 36 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 48 48" aria-hidden>
      <defs>
        <linearGradient id="lg" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#ff9a4d" />
          <stop offset="1" stopColor="#b83b0d" />
        </linearGradient>
      </defs>
      <path d="M24 2 44 13v22L24 46 4 35V13z" fill="#14171c" stroke="url(#lg)" strokeWidth="2.4" />
      <path d="M30 17c-1.5-3-8-4-10.5-.8-2.6 3.3.6 5.3 4.6 6.6 4.6 1.5 7.4 3.6 4.6 7.4-2.7 3.6-9.7 2.2-11.6-1.6" fill="none" stroke="url(#lg)" strokeWidth="3.4" strokeLinecap="round" />
      <path d="M36 8l-3 6M39 12l-5 3" stroke="#ff853d" strokeWidth="1.6" strokeLinecap="round" opacity=".8" />
    </svg>
  )
}

export function Wordmark({ compact }: { compact?: boolean }) {
  if (compact) return <LogoMark size={30} />
  return (
    <div className="flex items-center gap-2.5">
      <LogoMark />
      <div className="leading-none">
        <div className="text-[10px] font-semibold uppercase tracking-[0.32em] text-fg2">inFAMOUS</div>
        <div className="bg-gradient-to-b from-[#ffb070] to-accent-deep bg-clip-text text-[19px] font-black uppercase italic tracking-tight text-transparent">Second Son</div>
        <div className="mt-0.5 text-[10px] uppercase tracking-[0.22em] text-muted">Localization Studio</div>
      </div>
    </div>
  )
}
