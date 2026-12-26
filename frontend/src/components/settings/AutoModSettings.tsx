/**
 * AutoModSettings — server settings › "Moderação assistida" (backend `Dissonance.AutoMod`).
 *
 * For the owner ("Gerenciar servidor"): turning it on, and the server's banned words.
 * For moderators (owner, "Gerenciar membros" or "Apagar mensagens"): the review queue. Each
 * flagged message shows who, where, how serious, why (the rules' category, or Claude's
 * sentence), the conversation before it on demand, and the decisions: it's fine, delete it,
 * time out, kick or ban. Nothing is ever done by itself.
 */

import { useState, type KeyboardEvent } from 'react'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { useNavigate } from 'react-router-dom'
import { ArrowUpRight, Ban, Check, ChevronDown, Clock, Info, LogOut, ShieldCheck, Sparkles, Trash2, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import {
  useAutoModSettings,
  useModFlags,
  useResolveFlag,
  useUpdateAutoMod,
  type AutoModAccess,
  type FlagAction,
  type ModFlag,
} from '@/hooks/useAutoMod'
import type { ServerDetail, ServerMemberInfo } from '@/hooks/useServers'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { TimeoutDialog } from '@/components/settings/TimeoutDialog'
import { ConfirmRemove } from '@/components/settings/MemberModView'
import { jumpToMessage } from '@/lib/jumpToMessage'
import { translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import i18n, { dateLocale } from '@/i18n'

// Severity in form and color: red when someone may be in danger, amber for clear offences,
// the theme's quiet gray for borderline ones.
const SEVERITY_STYLE: Record<ModFlag['severity'], string> = {
  high: 'bg-danger/15 text-text-danger',
  medium: 'bg-warning/15 text-text-warning',
  low: 'bg-bg-surface text-text-secondary',
}
const SEVERITY_EDGE: Record<ModFlag['severity'], string> = {
  high: 'border-danger',
  medium: 'border-warning',
  low: 'border-border',
}

export function AutoModSettings({ server, access, onJump }: { server: ServerDetail; access: AutoModAccess; onJump: () => void }) {
  const { t } = useTranslation()
  const { data: settings, isLoading } = useAutoModSettings(server.id, true)
  const [tab, setTab] = useState<'open' | 'closed'>('open')

  return (
    <>
      <SettingsHeader icon={ShieldCheck} color="#35C98A" title={t('serverSettings.tabs.automod')} subtitle={t('automod.subtitle')} />
      <SettingsBody>
        <div className="space-y-5">
          {access.canManage && settings && <SettingsCard serverId={server.id} settings={settings} />}

          {access.canReview && (
            <section className={`overflow-hidden ${SETTINGS_CARD}`} aria-label={t('automod.queue')}>
              <div className="flex flex-wrap items-center justify-between gap-3 px-4 pt-3 pb-2">
                <p className="text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('automod.queue')}</p>
                <div role="tablist" className="inline-flex rounded-lg bg-bg-rail p-0.5 gap-0.5">
                  {(['open', 'closed'] as const).map((id) => (
                    <button
                      key={id}
                      type="button"
                      role="tab"
                      aria-selected={tab === id}
                      onClick={() => setTab(id)}
                      className={`h-7 px-2.5 rounded-md text-xs font-bold flex items-center gap-1.5 transition-colors cursor-pointer ${
                        tab === id ? 'bg-bg-surface text-text-primary' : 'text-text-muted hover:text-text-primary'
                      }`}
                    >
                      {t(id === 'open' ? 'automod.pending' : 'automod.reviewed')}
                      {id === 'open' && (settings?.open ?? 0) > 0 && (
                        <span className="min-w-5 h-5 px-1.5 rounded-full bg-danger text-white text-[10px] tabular-nums flex items-center justify-center">
                          {settings?.open}
                        </span>
                      )}
                    </button>
                  ))}
                </div>
              </div>
              {!isLoading && settings && !settings.enabled && !access.canManage && tab === 'open' && (settings.open ?? 0) === 0 ? (
                <p className="border-t border-line py-8 text-center text-sm text-text-muted">{t('automod.off')}</p>
              ) : (
                <Queue server={server} status={tab} access={access} onJump={onJump} />
              )}
            </section>
          )}
        </div>
      </SettingsBody>
    </>
  )
}

function SettingsCard({ serverId, settings }: { serverId: string; settings: { enabled: boolean; words: string[]; aiAvailable: boolean } }) {
  const { t } = useTranslation()
  const update = useUpdateAutoMod()
  const [draft, setDraft] = useState('')

  async function save(body: { enabled?: boolean; words?: string[] }) {
    try {
      await update.mutateAsync({ serverId, ...body })
    } catch (err) {
      toast.error(t('automod.saveFailed'), translateApiError(err instanceof Error ? err.message : null, i18n.t('common.tryAgainSentence')))
    }
  }

  function addWord() {
    const word = draft.trim()
    if (!word) return
    setDraft('')
    if (settings.words.some((w) => w.toLowerCase() === word.toLowerCase())) return
    void save({ words: [...settings.words, word] })
  }

  function onKey(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault()
      addWord()
    } else if (e.key === 'Backspace' && draft === '' && settings.words.length > 0) {
      void save({ words: settings.words.slice(0, -1) })
    }
  }

  return (
    <section className={`${SETTINGS_CARD} divide-y divide-line`}>
      <div className="flex items-start justify-between gap-4 p-4">
        <div className="min-w-0">
          <p className="text-sm font-bold text-text-primary">{t('automod.enable')}</p>
          <p className="mt-0.5 text-xs text-text-secondary leading-relaxed">{t('automod.enableHint')}</p>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={settings.enabled}
          aria-label={t('automod.enable')}
          disabled={update.isPending}
          onClick={() => void save({ enabled: !settings.enabled })}
          data-testid="automod-toggle"
          className={`relative shrink-0 w-10 h-6 rounded-full transition-colors cursor-pointer disabled:opacity-60 ${
            settings.enabled ? 'bg-success' : 'bg-border'
          }`}
        >
          <span className={`absolute top-0.5 left-0.5 w-5 h-5 rounded-full bg-white transition-transform ${settings.enabled ? 'translate-x-4' : ''}`} />
        </button>
      </div>

      <p className="flex items-start gap-2 px-4 py-3 text-xs text-text-secondary leading-relaxed">
        {settings.aiAvailable ? (
          <Sparkles size={14} className="mt-px shrink-0 text-text-brand" aria-hidden />
        ) : (
          <Info size={14} className="mt-px shrink-0 text-text-muted" aria-hidden />
        )}
        {t(settings.aiAvailable ? 'automod.aiOn' : 'automod.aiOff')}
      </p>

      <div className="p-4">
        <label htmlFor="automod-word" className="text-[11px] font-extrabold uppercase tracking-wider text-text-muted">
          {t('automod.words')}
        </label>
        <p className="mt-1 text-xs text-text-secondary leading-relaxed">{t('automod.wordsHint')}</p>
        <div className="mt-2.5 flex flex-wrap items-center gap-1.5 rounded-lg bg-bg-rail p-2 shadow-[inset_0_0_0_1px_var(--color-line)] focus-within:shadow-[inset_0_0_0_1.5px_var(--color-brand)]">
          {settings.words.map((w) => (
            <span key={w} className="inline-flex items-center gap-1 rounded-md bg-bg-surface pl-2 pr-1 py-1 text-xs font-semibold text-text-normal">
              {w}
              <button
                type="button"
                onClick={() => void save({ words: settings.words.filter((x) => x !== w) })}
                aria-label={t('automod.removeWord', { word: w })}
                className="w-4 h-4 rounded flex items-center justify-center text-text-muted hover:text-white hover:bg-bg-active cursor-pointer"
              >
                <X size={11} />
              </button>
            </span>
          ))}
          <input
            id="automod-word"
            value={draft}
            onChange={(e) => setDraft(e.target.value.slice(0, 60))}
            onKeyDown={onKey}
            onBlur={addWord}
            placeholder={t('automod.wordsPlaceholder')}
            className="min-w-40 flex-1 bg-transparent px-1 py-1 text-[13px] text-text-primary placeholder:text-text-muted outline-none"
          />
        </div>
      </div>
    </section>
  )
}

function Queue({ server, status, access, onJump }: { server: ServerDetail; status: 'open' | 'closed'; access: AutoModAccess; onJump: () => void }) {
  const { t } = useTranslation()
  const { data: flags = [], isLoading, isError } = useModFlags(server.id, status, true)

  if (isLoading) return <p className="border-t border-line py-8 text-center text-sm text-text-muted">{t('common.loading')}</p>
  if (isError) return <p className="border-t border-line py-8 text-center text-sm text-text-danger">{t('automod.loadFailed')}</p>
  if (flags.length === 0) {
    return (
      <div className="border-t border-line px-6 py-10 text-center" data-testid="automod-empty">
        <div className="mx-auto mb-2.5 w-10 h-10 rounded-xl bg-success/15 text-text-success flex items-center justify-center">
          <ShieldCheck size={20} />
        </div>
        <p className="text-sm font-bold text-text-primary">{t(status === 'open' ? 'automod.empty' : 'automod.emptyReviewed')}</p>
        {status === 'open' && <p className="mt-1 text-xs text-text-muted">{t('automod.emptyHint')}</p>}
      </div>
    )
  }
  return (
    <div>
      {flags.map((f) => (
        <FlagCard key={f.id} flag={f} server={server} access={access} onJump={onJump} />
      ))}
    </div>
  )
}

/** "há 5 min", "ontem": when it was flagged, in the reader's language. */
function ago(iso: string) {
  const diff = (Date.parse(iso) - Date.now()) / 1000
  const rtf = new Intl.RelativeTimeFormat(dateLocale(), { numeric: 'auto' })
  const steps: [number, Intl.RelativeTimeFormatUnit][] = [[60, 'second'], [60, 'minute'], [24, 'hour'], [7, 'day']]
  let value = diff
  for (const [size, unit] of steps) {
    if (Math.abs(value) < size) return rtf.format(Math.round(value), unit)
    value /= size
  }
  return new Date(iso).toLocaleDateString(dateLocale(), { day: 'numeric', month: 'short' })
}

function FlagCard({ flag, server, access, onJump }: { flag: ModFlag; server: ServerDetail; access: AutoModAccess; onJump: () => void }) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const resolve = useResolveFlag()
  const [showContext, setShowContext] = useState(false)
  const [dialog, setDialog] = useState<null | 'timeout' | 'kick' | 'ban'>(null)
  const member: ServerMemberInfo | undefined = server.members?.find((m) => m.userId === flag.author?.id)
  const name = flag.author?.displayName ?? t('automod.authorGone')
  const open = flag.status === 'open'

  async function decide(action: FlagAction) {
    try {
      await resolve.mutateAsync({ serverId: server.id, flagId: flag.id, action })
      toast.success(t(`automod.done.${action}`))
    } catch (err) {
      toast.error(t('automod.resolveFailed'), translateApiError(err instanceof Error ? err.message : null, i18n.t('common.tryAgainSentence')))
    }
  }

  function jump() {
    if (!flag.messageId) return
    onJump()
    navigate(`/app/servers/${server.id}/channels/${flag.channelId}`)
    jumpToMessage(flag.messageId)
  }

  // Color by weight: neutral for "it's fine", red only for deleting, the moderation orange for a
  // timeout; kick and ban stay quiet until pointed at, so the row isn't a wall of red.
  const action = (label: string, Icon: typeof Check, onClick: () => void, tone: 'neutral' | 'danger' | 'moderation' | 'quiet', testId?: string) => (
    <button
      type="button"
      onClick={onClick}
      disabled={resolve.isPending}
      data-testid={testId}
      className={`h-8 px-2.5 rounded-lg text-xs font-bold flex items-center gap-1.5 transition-colors cursor-pointer disabled:opacity-60 ${
        tone === 'neutral'
          ? 'bg-bg-surface text-text-primary hover:bg-bg-active'
          : tone === 'danger'
            ? 'text-text-danger hover:bg-danger/10'
            : tone === 'quiet'
              ? 'text-text-muted hover:text-text-danger hover:bg-danger/10'
              : 'text-moderation hover:bg-moderation/10'
      }`}
    >
      <Icon size={14} />
      {label}
    </button>
  )

  return (
    <article className="border-t border-line px-4 py-4" data-testid="automod-flag">
      <div className="flex items-start gap-3">
        <Avatar.Root className="size-9 shrink-0 overflow-hidden rounded-[10px] bg-bg-surface">
          <PersonImage src={flag.author?.avatarUrl ?? undefined} alt="" className="size-full object-cover" />
          <Avatar.Fallback className="flex size-full items-center justify-center bg-brand text-xs font-semibold text-white">
            {name[0]?.toUpperCase()}
          </Avatar.Fallback>
        </Avatar.Root>

        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className="text-sm font-bold text-text-primary">{name}</span>
            <span className="text-xs text-text-muted">
              {flag.channelName ? `#${flag.channelName} · ` : ''}
              {ago(flag.createdAt)}
            </span>
            <span className={`rounded-full px-2 py-0.5 text-[10px] font-extrabold uppercase tracking-wide ${SEVERITY_STYLE[flag.severity]}`}>
              {t(`automod.severity.${flag.severity}`)}
            </span>
            <span
              className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-bold ${
                flag.source === 'ai' ? 'bg-brand/15 text-text-brand' : 'bg-bg-surface text-text-secondary'
              }`}
              title={t(`automod.sourceHint.${flag.source}`)}
            >
              {flag.source === 'ai' && <Sparkles size={10} aria-hidden />}
              {t(`automod.source.${flag.source}`)}
            </span>
          </div>

          <div className="mt-1.5 flex flex-wrap gap-1">
            {flag.categories.map((c) => (
              <span key={c} className="rounded-md bg-bg-surface px-1.5 py-0.5 text-[11px] font-semibold text-text-normal">
                {t(`automod.category.${c}`)}
              </span>
            ))}
          </div>

          {flag.reason && <p className="mt-2 text-[13px] text-text-secondary leading-relaxed">{flag.reason}</p>}

          {flag.context.length > 0 && (
            <button
              type="button"
              onClick={() => setShowContext((v) => !v)}
              aria-expanded={showContext}
              className="mt-2 inline-flex items-center gap-1 text-xs font-semibold text-text-muted hover:text-text-primary cursor-pointer"
            >
              <ChevronDown size={13} className={`transition-transform ${showContext ? '' : '-rotate-90'}`} />
              {t(showContext ? 'automod.hideContext' : 'automod.showContext')}
            </button>
          )}
          <div className="mt-2 rounded-lg bg-bg-rail text-sm">
            {showContext &&
              flag.context.map((m, i) => (
                <p key={i} className="px-3 py-1 text-text-muted break-words first:pt-2">
                  <span className="font-semibold text-text-secondary">{m.author}:</span> {m.content}
                </p>
              ))}
            <p className={`border-l-2 px-3 py-2 text-text-normal whitespace-pre-wrap break-words ${SEVERITY_EDGE[flag.severity]}`}>
              {flag.content}
            </p>
          </div>

          {open ? (
            <div className="mt-3 flex flex-wrap items-center gap-1.5">
              {action(t('automod.action.dismiss'), Check, () => void decide('dismiss'), 'neutral', 'automod-dismiss')}
              {access.canDelete && flag.messageId && action(t('automod.action.delete'), Trash2, () => void decide('delete'), 'danger', 'automod-delete')}
              {access.canModerateMembers && member && (
                <>
                  {action(t('automod.action.timeout'), Clock, () => setDialog('timeout'), 'moderation')}
                  {action(t('automod.action.kick'), LogOut, () => setDialog('kick'), 'quiet')}
                  {action(t('automod.action.ban'), Ban, () => setDialog('ban'), 'quiet')}
                </>
              )}
              {flag.messageId && (
                <button
                  type="button"
                  onClick={jump}
                  className="ml-auto h-8 px-2 rounded-lg text-xs font-semibold text-text-link hover:underline flex items-center gap-1 cursor-pointer"
                >
                  {t('automod.jump')}
                  <ArrowUpRight size={13} />
                </button>
              )}
            </div>
          ) : (
            <p className="mt-2.5 text-xs text-text-muted">
              {t('automod.reviewedBy', {
                action: t(`automod.done.${flag.action ?? 'dismiss'}`),
                name: flag.reviewedBy?.displayName ?? '?',
                when: flag.reviewedAt ? ago(flag.reviewedAt) : '',
              })}
            </p>
          )}
        </div>
      </div>

      {dialog === 'timeout' && member && (
        <TimeoutDialog serverId={server.id} member={member} onClose={() => setDialog(null)} onDone={() => void decide('timeout')} />
      )}
      {(dialog === 'kick' || dialog === 'ban') && member && (
        <ConfirmRemove
          kind={dialog}
          serverId={server.id}
          serverName={server.name}
          member={member}
          onClose={() => setDialog(null)}
          onDone={() => void decide(dialog)}
        />
      )}
    </article>
  )
}
