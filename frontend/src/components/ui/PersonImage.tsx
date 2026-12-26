/**
 * A person's photo (or a server's) inside an `Avatar.Root`. A moving one (a GIF) stands still
 * and plays only while the person talks (`playing`), with the mouse over it, or where it is
 * the subject (`always`: their profile).
 */
import { useState } from 'react'
import * as Avatar from '@radix-ui/react-avatar'
import { useStillImage } from '@/hooks/useStillImage'

interface Props {
  src?: string | null
  alt: string
  className?: string
  playing?: boolean
  always?: boolean
}

function usePlayed({ src, playing, always }: Props) {
  const still = useStillImage(always ? undefined : src)
  const [hovered, setHovered] = useState(false)
  return {
    still: always ? (src ?? undefined) : still,
    shown: always || playing || hovered ? (src ?? undefined) : still,
    hover: { onPointerEnter: () => setHovered(true), onPointerLeave: () => setHovered(false) },
  }
}

export function PersonImage(props: Props) {
  const { still, shown, hover } = usePlayed(props)
  // The photo's state is the still one's: starting to play doesn't bring the initials back.
  return (
    <Avatar.Image asChild src={still}>
      <img src={shown} alt={props.alt} className={props.className} {...hover} />
    </Avatar.Image>
  )
}

/** The same, outside an `Avatar.Root`. */
export function PlainPersonImage(props: Props) {
  const { shown, hover } = usePlayed(props)
  return <img src={shown} alt={props.alt} className={props.className} {...hover} />
}
