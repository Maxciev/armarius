// Armarius's logo: two books standing, a third leaning against them. One colour (the text's or
// the accent's, whatever surrounds it), so it follows every theme. The same drawing makes the app
// icons (scripts/app-icon.py) and the favicon (public/favicon.svg).

export function Logo({ size = 26, strokeWidth = 1.8 }: { size?: number; strokeWidth?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={strokeWidth} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="4" y="4" width="4" height="16" rx="1" />
      <rect x="8" y="4" width="4" height="16" rx="1" />
      <rect x="16.2" y="4.4" width="3.4" height="15.6" rx="1" transform="rotate(-13 19.6 20)" />
    </svg>
  );
}
