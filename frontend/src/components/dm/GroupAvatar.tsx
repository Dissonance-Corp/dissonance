import { Users } from 'lucide-react'

/** A group DM's picture: its icon, or a group glyph on the brand color when it has none. */
export function GroupAvatar({
  iconUrl,
  name,
  size = 36,
  rounded = 'rounded-[10px]',
}: {
  iconUrl: string | null | undefined
  name: string
  size?: number
  rounded?: string
}) {
  return (
    <div
      className={`${rounded} overflow-hidden flex items-center justify-center bg-brand text-white shrink-0`}
      style={{ width: size, height: size }}
      data-testid="group-avatar"
    >
      {iconUrl ? <img src={iconUrl} alt={name} className="w-full h-full object-cover" /> : <Users size={Math.round(size * 0.5)} aria-hidden />}
    </div>
  )
}
