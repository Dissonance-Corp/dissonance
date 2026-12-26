/** The channel's topic in the channel header, after the name (hidden on phones and when empty). */
export function ChannelTopic({ topic }: { topic: string | null | undefined }) {
  const text = topic?.trim()
  if (!text) return null
  return (
    <span className="hidden sm:flex min-w-0 items-center gap-2.5" data-testid="channel-topic">
      <span aria-hidden className="h-4 w-px shrink-0 bg-bg-surface" />
      <span className="truncate text-[13px] text-text-muted" title={text}>
        {text}
      </span>
    </span>
  )
}
