/** "hoje às 21:04" / "amanhã às 21:04" / a date: until when a clip stays. */
export function clipUntil(
  expiresAt: string,
  now: Date,
  locale: string,
  t: (k: string, o?: Record<string, string>) => string,
): string {
  const at = new Date(expiresAt);
  const time = at.toLocaleTimeString(locale, {
    hour: "2-digit",
    minute: "2-digit",
  });
  const day = (d: Date) =>
    new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((day(at) - day(now)) / 86_400_000);
  if (days === 0) return t("chat.clipUntilToday", { time });
  if (days === 1) return t("chat.clipUntilTomorrow", { time });
  return t("chat.clipUntilDate", { date: at.toLocaleDateString(locale), time });
}
