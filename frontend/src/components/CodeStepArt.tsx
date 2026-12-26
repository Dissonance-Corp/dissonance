const BRAND = '#7667F5'
const LINE = '#3C3F48'

/**
 * The picture over the sign-in code step: what the person has to open. An authenticator
 * app (a phone showing a six-digit code and its 30-second ring) for the two-factor step,
 * an e-mail with a check for the code sent to a new device. Decorative: the title and
 * the hint already say it in words.
 */
export function CodeStepArt({ kind }: { kind: 'authenticator' | 'mail' }) {
  return (
    <svg width="120" height="112" viewBox="0 0 120 112" fill="none" aria-hidden="true" focusable="false">
      <circle cx="60" cy="56" r="52" fill={BRAND} fillOpacity="0.14" />
      {kind === 'authenticator' ? (
        <>
          <rect x="33" y="8" width="54" height="96" rx="11" fill="#1B1C20" stroke="#6B7080" strokeWidth="2" />
          <line x1="52" y1="15" x2="68" y2="15" stroke={LINE} strokeWidth="3" strokeLinecap="round" />
          <text
            x="60"
            y="50"
            textAnchor="middle"
            fontFamily="ui-monospace, SFMono-Regular, Menlo, monospace"
            fontSize="11"
            fontWeight="700"
            fill="#FFFFFF"
          >
            482 915
          </text>
          <circle cx="60" cy="78" r="10" stroke={LINE} strokeWidth="3.5" />
          <circle
            cx="60"
            cy="78"
            r="10"
            stroke={BRAND}
            strokeWidth="3.5"
            strokeLinecap="round"
            strokeDasharray="45 63"
            transform="rotate(-90 60 78)"
          />
        </>
      ) : (
        <>
          <rect x="21" y="30" width="78" height="54" rx="9" fill="#1B1C20" stroke="#6B7080" strokeWidth="2" />
          <polyline points="23,34 60,62 97,34" stroke="#6B7080" strokeWidth="2" strokeLinejoin="round" />
          <circle cx="90" cy="82" r="15" fill={BRAND} stroke="#202127" strokeWidth="3" />
          <polyline
            points="83,82 88,87 97,77"
            stroke="#FFFFFF"
            strokeWidth="3"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </>
      )}
    </svg>
  )
}
