/**
 * Mini equalizer shown at the end of a voice list row while that person talks:
 * three green bars bouncing (styles: `.speaking-bars` in index.css).
 */
export function SpeakingBars({ className = '' }: { className?: string }) {
  return (
    <span role="img" aria-label="Falando" className={`speaking-bars ${className}`}>
      <span />
      <span />
      <span />
    </span>
  )
}
