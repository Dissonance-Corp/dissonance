/**
 * "Cargos" section of the server settings: the role list (like Discord's) and the editor
 * for one role (display, permissions, members). Rules mirror the backend: only roles
 * strictly below your highest one are editable, and you cannot grant permissions you lack.
 */

import { useEffect, useMemo, useState } from 'react'
import * as DropdownMenu from '@radix-ui/react-dropdown-menu'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Dialog from '@radix-ui/react-dialog'
import {
  ArrowLeft,
  ChevronRight,
  Eye,
  Lock,
  MoreHorizontal,
  Pencil,
  Search,
  Shield,
  User,
  Users,
  X,
  Check,
  ArrowUp,
  ArrowDown,
  Trash2,
  Loader2,
  Plus,
  Sparkles,
} from 'lucide-react'
import type { ServerDetail } from '@/hooks/useServers'
import {
  useRoles,
  useCreateRole,
  useUpdateRole,
  useDeleteRole,
  useReorderRoles,
  useSetMemberRole,
  type RoleWithCount,
  type RoleAttrs,
} from '@/hooks/useRoles'
import { MODERATION_PERMISSIONS, PERMISSION_GROUPS, ROLE_COLORS, ROLE_SUGGESTIONS, hasPermission, type RoleSuggestion } from '@/lib/permissions'
import { canEditRole, roleAssignBlockReason, type RoleAccess } from '@/lib/roleAccess'
import { useAuth } from '@/hooks/useAuth'
import { translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { useTranslation } from 'react-i18next'
import i18n from '@/i18n'

const DEFAULT_ROLE_COLOR = '#99AAB5'

function RoleIcon({ color, size = 18 }: { color?: string | null; size?: number }) {
  return <Shield size={size} className="shrink-0" fill={color ?? DEFAULT_ROLE_COLOR} color={color ?? DEFAULT_ROLE_COLOR} />
}

function errorMessage(err: unknown) {
  return translateApiError(err instanceof Error ? err.message : null, i18n.t('common.tryAgainSentence'))
}

interface Props {
  serverId: string
  server: ServerDetail
  access: RoleAccess
}

export function RolesSettings({ serverId, server, access }: Props) {
  const { t } = useTranslation()
  const { data: roles = [], isLoading } = useRoles(serverId)
  const createRole = useCreateRole()
  const deleteRole = useDeleteRole()
  const reorderRoles = useReorderRoles()
  const [editing, setEditing] = useState<string | null>(null)
  const [query, setQuery] = useState('')

  const defaultRole = roles.find((r) => r.isDefault)
  const customRoles = roles.filter((r) => !r.isDefault)
  const visibleRoles = useMemo(() => {
    const q = query.trim().toLowerCase()
    return q ? customRoles.filter((r) => r.name.toLowerCase().includes(q)) : customRoles
  }, [customRoles, query])

  const header = (
    <SettingsHeader
      icon={Shield}
      color="#F4B942"
      title={t('serverSettings.tabs.roles')}
      subtitle={t('serverSettings.sub.roles')}
    />
  )

  const editingRole = roles.find((r) => r.id === editing)
  if (editingRole) {
    return (
      <>
        {header}
        <SettingsBody>
          <RoleEditor
            key={editingRole.id}
            serverId={serverId}
            server={server}
            role={editingRole}
            access={access}
            onBack={() => setEditing(null)}
          />
        </SettingsBody>
      </>
    )
  }

  async function handleCreate() {
    try {
      const role = await createRole.mutateAsync({ serverId })
      setEditing(role.id)
    } catch (err) {
      toast.error(t('serverSettings.roles.createFailed'), errorMessage(err))
    }
  }

  async function handleMove(role: RoleWithCount, direction: -1 | 1) {
    const ids = customRoles.map((r) => r.id)
    const from = ids.indexOf(role.id)
    const to = from + direction
    if (to < 0 || to >= ids.length) return
    ;[ids[from], ids[to]] = [ids[to], ids[from]]
    try {
      await reorderRoles.mutateAsync({ serverId, roleIds: ids })
    } catch (err) {
      toast.error(t('serverSettings.roles.reorderFailed'), errorMessage(err))
    }
  }

  async function handleDelete(role: RoleWithCount) {
    if (!window.confirm(t('serverSettings.roles.deleteConfirm', { name: role.name }))) return
    try {
      await deleteRole.mutateAsync({ serverId, roleId: role.id })
      toast.success(t('serverSettings.roles.deleted'))
    } catch (err) {
      toast.error(t('serverSettings.roles.deleteFailed'), errorMessage(err))
    }
  }

  return (
    <>
    {header}
    <SettingsBody>
      {defaultRole && (
        <button
          type="button"
          onClick={() => setEditing(defaultRole.id)}
          className={`flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-bg-primary transition-colors cursor-pointer ${SETTINGS_CARD}`}
        >
          <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-bg-surface text-text-secondary">
            <Users size={18} />
          </span>
          <span className="min-w-0 flex-1">
            <span className="block text-[15px] font-semibold text-text-primary">{t('serverSettings.roles.defaultPermissions')}</span>
            <span className="block text-xs text-text-secondary">{t('serverSettings.roles.everyoneHint')}</span>
          </span>
          <ChevronRight size={18} className="shrink-0 text-text-secondary" />
        </button>
      )}

      <div className="mt-6 flex items-center gap-3">
        <div className="relative flex-1">
          <Search size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-text-muted pointer-events-none" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t('serverSettings.roles.search')}
            aria-label={t('serverSettings.roles.search')}
            className="w-full h-10 pl-9 pr-3 rounded-lg bg-bg-column text-sm text-text-primary placeholder-text-muted outline-none border border-border/60 focus:border-brand"
          />
        </div>
        {access.canManageRoles && (
          <button
            type="button"
            onClick={handleCreate}
            disabled={createRole.isPending}
            className="h-10 shrink-0 rounded-lg bg-brand px-4 text-sm font-medium text-white hover:bg-brand-hover transition-colors cursor-pointer disabled:opacity-60"
          >
            {t('serverSettings.roles.create')}
          </button>
        )}
      </div>
      <p className="mt-2 text-xs text-text-secondary">
        {/* The menu's icon sits where the sentence says {menu}. */}
        {t('serverSettings.roles.orderHint', { menu: '\u0000' })
          .split('\u0000')
          .flatMap((part, i) => (i === 0 ? [part] : [<MoreHorizontal key={i} size={12} className="inline align-middle" />, part]))}
      </p>

      <div className="mt-6 flex items-center border-b border-border/60 pb-2 text-xs font-semibold text-text-secondary">
        <span className="flex-1">{t('serverSettings.roles.listHeader', { n: customRoles.length })}</span>
        <span className="w-24 text-center">{t('serverSettings.tabs.members')}</span>
        <span className="w-[84px]" />
      </div>

      {isLoading ? (
        <p className="py-6 text-center text-sm text-text-muted">{t('serverSettings.roles.loading')}</p>
      ) : visibleRoles.length === 0 ? (
        <p className="py-6 text-center text-sm text-text-muted">
          {t(customRoles.length === 0 ? 'serverSettings.roles.noneYet' : 'serverSettings.roles.noneFound')}
        </p>
      ) : (
        <ul className="divide-y divide-border/40">
          {visibleRoles.map((role) => {
            const editable = canEditRole(role, access)
            const index = customRoles.indexOf(role)
            return (
              <li key={role.id} className="flex items-center gap-3 py-2.5">
                <button
                  type="button"
                  onClick={() => setEditing(role.id)}
                  className="flex min-w-0 flex-1 items-center gap-2.5 text-left cursor-pointer"
                >
                  <RoleIcon color={role.color} />
                  <span className="truncate text-[15px] font-medium text-text-primary">{role.name}</span>
                  {!editable && <Lock size={13} className="shrink-0 text-text-muted" aria-label={t('serverSettings.roles.aboveYours')} />}
                </button>
                <span className="flex w-24 items-center justify-center gap-1 text-sm text-text-secondary">
                  {role.memberCount ?? 0}
                  <User size={14} />
                </span>
                <div className="flex w-[84px] justify-end gap-1.5">
                  <button
                    type="button"
                    onClick={() => setEditing(role.id)}
                    title={t(editable ? 'serverSettings.roles.edit' : 'serverSettings.roles.view')}
                    aria-label={t(editable ? 'serverSettings.roles.editNamed' : 'serverSettings.roles.viewNamed', { name: role.name })}
                    className="flex size-9 items-center justify-center rounded-lg bg-bg-surface text-text-normal hover:bg-bg-active transition-colors cursor-pointer"
                  >
                    {editable ? <Pencil size={15} /> : <Eye size={16} />}
                  </button>
                  <DropdownMenu.Root>
                    <DropdownMenu.Trigger asChild>
                      <button
                        type="button"
                        disabled={!editable}
                        title={t('common.moreOptions')}
                        aria-label={t('serverSettings.roles.moreOptionsOf', { name: role.name })}
                        className="flex size-9 items-center justify-center rounded-lg bg-bg-surface text-text-normal hover:bg-bg-active transition-colors cursor-pointer disabled:cursor-default disabled:opacity-40"
                      >
                        <MoreHorizontal size={16} />
                      </button>
                    </DropdownMenu.Trigger>
                    <DropdownMenu.Portal>
                      <DropdownMenu.Content
                        align="end"
                        sideOffset={4}
                        className="z-[60] min-w-44 rounded-lg border border-border bg-bg-rail p-1.5 text-sm shadow-2xl"
                      >
                        {/* Moving up is only possible while the role above is also below me. */}
                        <MenuItem
                          icon={<ArrowUp size={14} />}
                          label={t('serverSettings.roles.moveUp')}
                          disabled={index <= 0 || !canEditRole(customRoles[index - 1], access)}
                          onSelect={() => handleMove(role, -1)}
                        />
                        <MenuItem
                          icon={<ArrowDown size={14} />}
                          label={t('serverSettings.roles.moveDown')}
                          disabled={index >= customRoles.length - 1}
                          onSelect={() => handleMove(role, 1)}
                        />
                        <DropdownMenu.Separator className="my-1 h-px bg-border" />
                        <MenuItem icon={<Trash2 size={14} />} label={t('serverSettings.roles.delete')} danger onSelect={() => handleDelete(role)} />
                      </DropdownMenu.Content>
                    </DropdownMenu.Portal>
                  </DropdownMenu.Root>
                </div>
              </li>
            )
          })}
        </ul>
      )}

      {access.canManageRoles && !isLoading && <RoleSuggestions serverId={serverId} roles={roles} access={access} />}
    </SettingsBody>
    </>
  )
}

/**
 * "Sugestões" (R7): new servers only come with @everyone, so the common roles are offered here
 * with their permissions ready. Each disappears once the server has a role with its name, and
 * only shows when I can grant everything it carries.
 */
function RoleSuggestions({ serverId, roles, access }: { serverId: string; roles: RoleWithCount[]; access: RoleAccess }) {
  const { t } = useTranslation()
  const createRole = useCreateRole()
  const [creating, setCreating] = useState<string | null>(null)

  const taken = new Set(roles.map((r) => r.name.trim().toLowerCase()))
  const offered = ROLE_SUGGESTIONS.filter(
    (s) =>
      !taken.has(t(s.label).toLowerCase()) &&
      !taken.has(s.englishName.toLowerCase()) &&
      (s.permissions & ~access.myPermissions) === 0,
  )
  if (offered.length === 0) return null

  async function add(suggestion: RoleSuggestion) {
    const name = t(suggestion.label)
    setCreating(suggestion.key)
    try {
      await createRole.mutateAsync({
        serverId,
        attrs: { name, color: suggestion.color, hoist: true, permissions: suggestion.permissions },
      })
      toast.success(t('serverSettings.roles.suggest.created', { name }))
    } catch (err) {
      toast.error(t('serverSettings.roles.createFailed'), errorMessage(err))
    } finally {
      setCreating(null)
    }
  }

  return (
    <section className={`mt-6 p-4 ${SETTINGS_CARD}`} aria-label={t('serverSettings.roles.suggestions')}>
      <p className="flex items-center gap-2 text-sm font-bold text-text-primary">
        <Sparkles size={15} className="text-brand" />
        {t('serverSettings.roles.suggestions')}
      </p>
      <p className="mt-1 text-xs text-text-secondary">{t('serverSettings.roles.suggestionsHint')}</p>
      <ul className="mt-3 space-y-2">
        {offered.map((s) => {
          const name = t(s.label)
          return (
            <li key={s.key} data-testid="role-suggestion" className="flex items-center gap-3 rounded-lg bg-bg-primary px-3 py-2.5">
              <RoleIcon color={s.color} />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[15px] font-medium text-text-primary">{name}</span>
                <span className="block text-xs text-text-secondary">{t(`${s.label}Hint`)}</span>
              </span>
              <button
                type="button"
                onClick={() => add(s)}
                disabled={creating !== null}
                aria-label={t('serverSettings.roles.suggest.addNamed', { name })}
                className="flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-bg-surface px-3 text-sm font-medium text-text-normal hover:bg-bg-active transition-colors cursor-pointer disabled:opacity-60"
              >
                {creating === s.key ? <Loader2 size={14} className="animate-spin" /> : <Plus size={14} />}
                {t('serverSettings.roles.suggest.add')}
              </button>
            </li>
          )
        })}
      </ul>
    </section>
  )
}

function MenuItem({
  icon,
  label,
  onSelect,
  danger = false,
  disabled = false,
}: {
  icon: React.ReactNode
  label: string
  onSelect: () => void
  danger?: boolean
  disabled?: boolean
}) {
  return (
    <DropdownMenu.Item
      disabled={disabled}
      onSelect={onSelect}
      className={`flex items-center justify-between gap-3 rounded-md px-2 py-1.5 outline-none cursor-pointer data-[disabled]:cursor-default data-[disabled]:opacity-40 ${
        danger ? 'text-danger data-[highlighted]:bg-danger data-[highlighted]:text-white' : 'text-text-normal data-[highlighted]:bg-brand data-[highlighted]:text-white'
      }`}
    >
      {label}
      {icon}
    </DropdownMenu.Item>
  )
}

// ---------------------------------------------------------------------------
// Editor
// ---------------------------------------------------------------------------

type EditorTab = 'display' | 'permissions' | 'members'

function RoleEditor({
  serverId,
  server,
  role,
  access,
  onBack,
}: {
  serverId: string
  server: ServerDetail
  role: RoleWithCount
  access: RoleAccess
  onBack: () => void
}) {
  const { t } = useTranslation()
  const updateRole = useUpdateRole()
  const deleteRole = useDeleteRole()
  const editable = canEditRole(role, access)
  const [tab, setTab] = useState<EditorTab>(role.isDefault ? 'permissions' : 'display')
  const [draft, setDraft] = useState<Required<RoleAttrs>>(() => toDraft(role))

  // Pick up server-side changes (e.g. after saving) unless the user is mid-edit.
  // Watches the saved fields, not `role`: a refetch with the same values must
  // not reset what the user is editing.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => setDraft(toDraft(role)), [role.name, role.color, role.hoist, role.permissions])

  const changes: RoleAttrs = {}
  if (!role.isDefault && draft.name !== role.name) changes.name = draft.name
  if (!role.isDefault && draft.color !== (role.color ?? null)) changes.color = draft.color
  if (!role.isDefault && draft.hoist !== !!role.hoist) changes.hoist = draft.hoist
  if (draft.permissions !== role.permissions) changes.permissions = draft.permissions
  const hasChanges = Object.keys(changes).length > 0

  async function save() {
    try {
      await updateRole.mutateAsync({ serverId, roleId: role.id, attrs: changes })
      toast.success(t('serverSettings.roles.saved'))
    } catch (err) {
      toast.error(t('serverSettings.roles.saveFailed'), errorMessage(err))
    }
  }

  async function handleDelete() {
    if (!window.confirm(t('serverSettings.roles.deleteConfirm', { name: role.name }))) return
    try {
      await deleteRole.mutateAsync({ serverId, roleId: role.id })
      toast.success(t('serverSettings.roles.deleted'))
      onBack()
    } catch (err) {
      toast.error(t('serverSettings.roles.deleteFailed'), errorMessage(err))
    }
  }

  const tabs: { id: EditorTab; label: string }[] = role.isDefault
    ? [{ id: 'permissions', label: t('serverSettings.roles.tabPermissions') }]
    : [
        { id: 'display', label: t('serverSettings.roles.tabDisplay') },
        { id: 'permissions', label: t('serverSettings.roles.tabPermissions') },
        { id: 'members', label: t('serverSettings.roles.tabMembers', { n: role.memberCount ?? 0 }) },
      ]

  return (
    <div className="max-w-[660px]">
      <button
        type="button"
        onClick={onBack}
        className="flex items-center gap-1.5 text-sm font-medium text-text-secondary hover:text-white transition-colors cursor-pointer"
      >
        <ArrowLeft size={16} />
        {t('serverSettings.roles.back')}
      </button>

      <div className="mt-4 flex items-center gap-2.5">
        {role.isDefault ? <Users size={20} className="text-text-secondary" /> : <RoleIcon color={draft.color} size={20} />}
        <h2 className="truncate text-xl font-semibold text-text-primary">
          {role.isDefault ? t('serverSettings.roles.defaultPermissions') : t('serverSettings.roles.editTitle', { name: draft.name || role.name })}
        </h2>
      </div>
      {role.isDefault && (
        <p className="mt-1 text-sm text-text-secondary">
          {t('serverSettings.roles.defaultHint')}
        </p>
      )}
      {!editable && (
        <p className="mt-3 flex items-center gap-2 rounded-lg bg-bg-surface px-3 py-2 text-xs text-text-secondary">
          <Lock size={14} className="shrink-0" />
          {access.canManageRoles
            ? t('serverSettings.roles.viewOnlyHierarchy')
            : t('serverSettings.roles.viewOnlyPermission')}
        </p>
      )}

      <div role="tablist" className="mt-5 flex gap-5 border-b border-border/60">
        {tabs.map((tb) => (
          <button
            key={tb.id}
            type="button"
            role="tab"
            aria-selected={tab === tb.id}
            onClick={() => setTab(tb.id)}
            className={`-mb-px border-b-2 pb-2 text-sm font-medium transition-colors cursor-pointer ${
              tab === tb.id ? 'border-brand text-text-primary' : 'border-transparent text-text-secondary hover:text-text-primary'
            }`}
          >
            {tb.label}
          </button>
        ))}
      </div>

      <div className="pt-6">
        {tab === 'display' && (
          <DisplayTab draft={draft} setDraft={setDraft} editable={editable} onDelete={handleDelete} />
        )}
        {tab === 'permissions' && (
          <PermissionsTab
            permissions={draft.permissions}
            original={role.permissions}
            onChange={(permissions) => setDraft((d) => ({ ...d, permissions }))}
            editable={editable}
            access={access}
            isDefault={role.isDefault}
          />
        )}
        {tab === 'members' && (
          <MembersTab serverId={serverId} server={server} role={role} editable={editable} access={access} />
        )}
      </div>

      {editable && hasChanges && (
        <div className="fixed bottom-6 left-1/2 -translate-x-1/2 w-[calc(100%-2rem)] max-w-[700px] z-10 flex items-center justify-between gap-3 rounded-xl bg-bg-rail px-4 py-3 shadow-2xl border border-border/60">
          <span className="text-sm text-text-primary">{t('common.unsaved')}</span>
          <div className="flex shrink-0 gap-2">
            <button
              type="button"
              onClick={() => setDraft(toDraft(role))}
              className="h-8 px-3 rounded-md text-sm font-medium text-text-primary hover:underline cursor-pointer"
            >
              {t('common.reset')}
            </button>
            <button
              type="button"
              onClick={save}
              disabled={updateRole.isPending || !draft.name.trim()}
              className="h-8 px-4 rounded-md text-sm font-medium bg-success hover:bg-success-hover text-white transition-colors cursor-pointer disabled:opacity-50"
            >
              {t(updateRole.isPending ? 'common.saving' : 'common.saveChanges')}
            </button>
          </div>
        </div>
      )}
    </div>
  )
}

function toDraft(role: RoleWithCount): Required<RoleAttrs> {
  return { name: role.name, color: role.color ?? null, hoist: !!role.hoist, permissions: role.permissions }
}

function Switch({
  checked,
  onChange,
  disabled,
  label,
}: {
  checked: boolean
  onChange: (v: boolean) => void
  disabled?: boolean
  label: string
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-6 w-10 shrink-0 items-center rounded-full transition-colors cursor-pointer disabled:cursor-not-allowed disabled:opacity-50 ${
        checked ? 'bg-success' : 'bg-border'
      }`}
    >
      <span
        className={`flex size-5 items-center justify-center rounded-full bg-white text-border shadow transition-transform ${
          checked ? 'translate-x-[18px] text-text-success' : 'translate-x-0.5'
        }`}
      >
        {checked ? <Check size={12} strokeWidth={3} /> : <X size={12} strokeWidth={3} />}
      </span>
    </button>
  )
}

function DisplayTab({
  draft,
  setDraft,
  editable,
  onDelete,
}: {
  draft: Required<RoleAttrs>
  setDraft: React.Dispatch<React.SetStateAction<Required<RoleAttrs>>>
  editable: boolean
  onDelete: () => void
}) {
  const { t } = useTranslation()
  return (
    <div className="space-y-8">
      <div>
        <label htmlFor="role-name" className="text-[15px] font-semibold text-text-primary">
          {t('serverSettings.roles.name')}
        </label>
        <input
          id="role-name"
          value={draft.name}
          maxLength={50}
          disabled={!editable}
          onChange={(e) => setDraft((d) => ({ ...d, name: e.target.value }))}
          className="mt-2 w-full h-10 px-3 rounded-lg bg-bg-column text-sm text-text-primary outline-none border border-border/60 focus:border-brand disabled:opacity-60"
        />
      </div>

      <div>
        <p className="text-[15px] font-semibold text-text-primary">{t('serverSettings.roles.color')}</p>
        <p className="mt-1 text-xs text-text-secondary">{t('serverSettings.roles.colorHint')}</p>
        <div className="mt-3 flex flex-wrap items-start gap-2">
          <button
            type="button"
            disabled={!editable}
            onClick={() => setDraft((d) => ({ ...d, color: null }))}
            title={t('serverSettings.roles.noColor')}
            aria-label={t('serverSettings.roles.noColor')}
            aria-pressed={draft.color === null}
            className={`flex h-12 w-14 items-center justify-center rounded-md border-2 bg-[#99AAB5] cursor-pointer disabled:cursor-not-allowed ${
              draft.color === null ? 'border-white' : 'border-transparent'
            }`}
          >
            {draft.color === null && <Check size={16} className="text-white" />}
          </button>
          <label
            title={t('serverSettings.roles.customColor')}
            className={`relative flex h-12 w-14 items-center justify-center rounded-md border-2 cursor-pointer ${
              draft.color && !ROLE_COLORS.includes(draft.color.toUpperCase()) ? 'border-white' : 'border-border'
            }`}
            style={{ background: draft.color ?? 'var(--color-bg-surface)' }}
          >
            <Pencil size={14} className="text-white drop-shadow" />
            <input
              type="color"
              disabled={!editable}
              aria-label={t('serverSettings.roles.customColor')}
              value={draft.color ?? '#99AAB5'}
              onChange={(e) => setDraft((d) => ({ ...d, color: e.target.value.toUpperCase() }))}
              className="absolute inset-0 opacity-0 cursor-pointer"
            />
          </label>
          <div className="grid grid-cols-10 gap-1.5">
            {ROLE_COLORS.map((c) => (
              <button
                key={c}
                type="button"
                disabled={!editable}
                onClick={() => setDraft((d) => ({ ...d, color: c }))}
                title={c}
                aria-label={t('serverSettings.roles.colorOf', { color: c })}
                aria-pressed={draft.color?.toUpperCase() === c}
                className="flex size-[22px] items-center justify-center rounded cursor-pointer disabled:cursor-not-allowed"
                style={{ background: c }}
              >
                {draft.color?.toUpperCase() === c && <Check size={12} className="text-white" />}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div className="flex items-start justify-between gap-6 border-t border-border/60 pt-6">
        <div>
          <p className="text-[15px] font-semibold text-text-primary">{t('serverSettings.roles.hoist')}</p>
          <p className="mt-1 text-xs text-text-secondary">{t('serverSettings.roles.hoistHint')}</p>
        </div>
        <Switch
          label={t('serverSettings.roles.hoist')}
          checked={draft.hoist}
          disabled={!editable}
          onChange={(hoist) => setDraft((d) => ({ ...d, hoist }))}
        />
      </div>

      {editable && (
        <div className="border-t border-border/60 pt-6">
          <button
            type="button"
            onClick={onDelete}
            className="h-9 rounded-md bg-danger/10 px-4 text-sm font-medium text-danger hover:bg-danger hover:text-white transition-colors cursor-pointer"
          >
            {t('serverSettings.roles.delete')}
          </button>
        </div>
      )}
    </div>
  )
}

function PermissionsTab({
  permissions,
  original,
  onChange,
  editable,
  access,
  isDefault,
}: {
  permissions: number
  original: number
  onChange: (perms: number) => void
  editable: boolean
  access: RoleAccess
  isDefault: boolean
}) {
  const { t } = useTranslation()
  // @everyone never moderates (R8): the backend refuses it, so it isn't offered. One already
  // on (from before) still shows, to be turned off.
  const offered = (bit: number) => !isDefault || (bit & MODERATION_PERMISSIONS) === 0 || hasPermission(original, bit)
  return (
    <div className="space-y-8">
      {isDefault && <p className="text-xs text-text-secondary">{t('serverSettings.roles.everyoneNoModeration')}</p>}
      {PERMISSION_GROUPS.map((group) => (
        <section key={group.title}>
          <h3 className="text-xs font-semibold uppercase tracking-wide text-text-secondary">{t(group.title)}</h3>
          <ul className="mt-2 divide-y divide-border/40">
            {group.permissions.filter((p) => offered(p.bit)).map((p) => {
              const on = hasPermission(permissions, p.bit)
              // Turning a permission on needs it yourself (unless it was already on); turning off is always fine.
              const canGrant = access.isOwner || hasPermission(access.myPermissions, p.bit) || hasPermission(original, p.bit)
              return (
                <li key={p.bit} className="flex items-start justify-between gap-6 py-4">
                  <div>
                    <p className="flex items-center gap-2 text-[15px] font-medium text-text-primary">
                      {t(p.label)}
                      {p.comingSoon && (
                        <span className="rounded bg-bg-surface px-1.5 py-0.5 text-[10px] font-semibold uppercase text-text-secondary">
                          {t('serverSettings.roles.comingSoon')}
                        </span>
                      )}
                    </p>
                    <p className="mt-1 text-xs text-text-secondary">{t(`${p.label}Hint`)}</p>
                  </div>
                  <Switch
                    label={t(p.label)}
                    checked={on}
                    disabled={!editable || (!on && !canGrant)}
                    onChange={(v) => onChange(v ? permissions | p.bit : permissions & ~p.bit)}
                  />
                </li>
              )
            })}
          </ul>
        </section>
      ))}
    </div>
  )
}

function MembersTab({
  serverId,
  server,
  role,
  editable,
  access,
}: {
  serverId: string
  server: ServerDetail
  role: RoleWithCount
  editable: boolean
  access: RoleAccess
}) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const setMemberRole = useSetMemberRole()
  const [query, setQuery] = useState('')
  const members = server.members ?? []
  const holds = (m: (typeof members)[number]) => (m.roleIds ?? (m.role ? [m.role.id] : [])).includes(role.id)
  // The server refuses people ranked at or above me, the owner and roles with more than I have.
  const blockedFor = (m: (typeof members)[number]) => roleAssignBlockReason(server, role, m, access, currentUser?.id)
  const holders = members.filter(holds)
  const q = query.trim().toLowerCase()
  const candidates = q
    ? members.filter((m) => !holds(m) && blockedFor(m) === null && m.displayName.toLowerCase().includes(q))
    : []

  async function toggle(userId: string, add: boolean) {
    try {
      await setMemberRole.mutateAsync({ serverId, userId, roleId: role.id, add })
      if (add) setQuery('')
    } catch (err) {
      toast.error(t(add ? 'serverSettings.roles.giveFailed' : 'serverSettings.roles.takeFailed'), errorMessage(err))
    }
  }

  return (
    <div>
      {editable && (
        <div className="relative">
          <Search size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-text-muted pointer-events-none" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t('serverSettings.roles.addMember')}
            aria-label={t('serverSettings.roles.addMemberAria')}
            className="w-full h-10 pl-9 pr-3 rounded-lg bg-bg-column text-sm text-text-primary placeholder-text-muted outline-none border border-border/60 focus:border-brand"
          />
          {q && (
            <ul className="absolute z-10 mt-1 max-h-64 w-full overflow-y-auto rounded-lg border border-border bg-bg-rail p-1 shadow-2xl">
              {candidates.length === 0 ? (
                <li className="px-3 py-2 text-sm text-text-muted">{t('serverSettings.roles.nobodyMatches')}</li>
              ) : (
                candidates.map((m) => (
                  <li key={m.userId}>
                    <button
                      type="button"
                      onClick={() => toggle(m.userId, true)}
                      className="flex w-full items-center gap-2.5 rounded-md px-2 py-1.5 text-left text-sm text-text-normal hover:bg-brand hover:text-white cursor-pointer"
                    >
                      <MemberAvatar name={m.displayName} url={m.avatarUrl} />
                      {m.displayName}
                    </button>
                  </li>
                ))
              )}
            </ul>
          )}
        </div>
      )}

      {holders.length === 0 ? (
        <p className="py-8 text-center text-sm text-text-muted">{t('serverSettings.roles.nobodyHas')}</p>
      ) : (
        <ul className="mt-4 divide-y divide-border/40">
          {holders.map((m) => (
            <li key={m.userId} className="flex items-center gap-3 py-2.5">
              <MemberAvatar name={m.displayName} url={m.avatarUrl} />
              <span className="min-w-0 flex-1 truncate text-sm font-medium" style={{ color: m.color ?? 'var(--color-text-primary)' }}>
                {m.displayName}
              </span>
              {editable && blockedFor(m) === null && (
                <button
                  type="button"
                  onClick={() => toggle(m.userId, false)}
                  title={t('serverSettings.roles.take')}
                  aria-label={t('serverSettings.roles.takeFrom', { name: m.displayName })}
                  className="flex size-8 items-center justify-center rounded-full text-text-secondary hover:bg-bg-surface hover:text-white transition-colors cursor-pointer"
                >
                  <X size={16} />
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

function MemberAvatar({ name, url }: { name: string; url: string | null }) {
  return (
    <Avatar.Root className="flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-full bg-brand">
      <PersonImage src={url ?? undefined} alt="" className="size-full object-cover" />
      <Avatar.Fallback className="text-xs font-bold text-white">{name[0]?.toUpperCase()}</Avatar.Fallback>
    </Avatar.Root>
  )
}

// ---------------------------------------------------------------------------
// Roles of one member (used in the "Membros" table): a count plus a modal to manage them
// ---------------------------------------------------------------------------

export function MemberRolesCell({
  serverId,
  server,
  userId,
  access,
}: {
  serverId: string
  server: ServerDetail
  userId: string
  access: RoleAccess
}) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const member = server.members?.find((m) => m.userId === userId)
  const roles = (server.roles ?? []).filter((r) => !r.isDefault)
  const heldIds = member?.roleIds ?? (member?.role ? [member.role.id] : [])
  const held = roles.filter((r) => heldIds.includes(r.id))
  const canManage = roles.some((r) => canEditRole(r, access))

  return (
    <div className="flex items-center justify-between gap-3">
      {/* The first two roles as chips in their colour, then "+N". */}
      <span
        className="flex min-w-0 items-center gap-1.5 whitespace-nowrap"
        title={held.map((r) => r.name).join(', ') || undefined}
      >
        {held.length === 0 && <span className="text-text-muted">{t('serverSettings.members.noRoles')}</span>}
        {held.slice(0, 2).map((r) => {
          const color = r.color ?? DEFAULT_ROLE_COLOR
          return (
            <span
              key={r.id}
              className="flex h-6 items-center gap-1.5 rounded-md px-2 text-xs font-bold text-text-primary"
              style={{ background: `${color}24` }}
            >
              <span className="size-2 shrink-0 rounded-full" style={{ background: color }} />
              {r.name}
            </span>
          )
        })}
        {held.length > 2 && (
          <span className="flex h-6 items-center rounded-md bg-bg-surface px-1.5 text-xs font-bold text-text-secondary">
            +{held.length - 2}
          </span>
        )}
      </span>

      {canManage && member && (
        <>
          <button
            type="button"
            onClick={() => setOpen(true)}
            aria-label={t('serverSettings.members.manageRolesOf', { name: member.displayName })}
            title={t('permissions.manageRoles')}
            className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-bg-surface text-text-secondary opacity-60 transition-all group-hover/row:opacity-100 hover:bg-bg-active hover:text-white focus-visible:opacity-100 cursor-pointer"
          >
            <Pencil size={14} />
          </button>
          <MemberRolesDialog
            open={open}
            onOpenChange={setOpen}
            serverId={serverId}
            server={server}
            userId={userId}
            access={access}
          />
        </>
      )}
    </div>
  )
}

export function MemberRolesDialog({
  open,
  onOpenChange,
  serverId,
  server,
  userId,
  access,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  serverId: string
  server: ServerDetail
  userId: string
  access: RoleAccess
}) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const setMemberRole = useSetMemberRole()
  const [query, setQuery] = useState('')
  const [saving, setSaving] = useState(false)
  const member = server.members?.find((m) => m.userId === userId)
  const roles = (server.roles ?? []).filter((r) => !r.isDefault)
  const initialHeldIds = useMemo(() => {
    return member?.roleIds ?? (member?.role ? [member.role.id] : [])
  }, [member])
  const [selectedRoleIds, setSelectedRoleIds] = useState<string[]>(initialHeldIds)

  useEffect(() => {
    if (open) {
      setSelectedRoleIds(initialHeldIds)
      setQuery('')
    }
  }, [open, initialHeldIds])

  const q = query.trim().toLowerCase()
  const visible = q ? roles.filter((r) => r.name.toLowerCase().includes(q)) : roles

  function toggle(roleId: string) {
    setSelectedRoleIds((prev) =>
      prev.includes(roleId) ? prev.filter((id) => id !== roleId) : [...prev, roleId]
    )
  }

  async function handleSave() {
    const toAdd = selectedRoleIds.filter((id) => !initialHeldIds.includes(id))
    const toRemove = initialHeldIds.filter((id) => !selectedRoleIds.includes(id))

    if (toAdd.length === 0 && toRemove.length === 0) {
      onOpenChange(false)
      return
    }

    setSaving(true)
    try {
      for (const roleId of toAdd) {
        await setMemberRole.mutateAsync({ serverId, userId, roleId, add: true })
      }
      for (const roleId of toRemove) {
        await setMemberRole.mutateAsync({ serverId, userId, roleId, add: false })
      }
      onOpenChange(false)
    } catch (err) {
      toast.error(t('serverSettings.roles.saveFailed'), errorMessage(err))
    } finally {
      setSaving(false)
    }
  }

  if (!member) return null

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(o) => {
        onOpenChange(o)
        if (!o) setQuery('')
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[60] bg-black/70" />
        <Dialog.Content
          aria-describedby={undefined}
          // No focus ring on the close button just for opening.
          onOpenAutoFocus={(e) => e.preventDefault()}
          className="fixed z-[60] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 flex max-h-[80dvh] w-[min(92vw,26rem)] flex-col overflow-hidden rounded-2xl border border-line bg-bg-primary text-text-primary shadow-2xl outline-none"
        >
          {/* Header strip in the member's top role colour, like the moderator view; plain without a role. */}
          <div
            className="flex items-center gap-3 border-b border-line px-5 py-4"
            style={member.color ? { background: `linear-gradient(120deg, ${member.color}3D, transparent 70%)` } : undefined}
          >
            <MemberAvatar name={member.displayName} url={member.avatarUrl ?? null} />
            <div className="min-w-0 flex-1">
              <Dialog.Title className="truncate text-base font-extrabold">{t('serverSettings.tabs.roles')}</Dialog.Title>
              <p className="truncate text-xs text-text-secondary">{member.displayName}</p>
            </div>
            <Dialog.Close
              aria-label={t('common.close')}
              className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-bg-rail/50 text-text-secondary hover:bg-bg-surface hover:text-white cursor-pointer"
            >
              <X size={18} />
            </Dialog.Close>
          </div>

          <div className="relative mx-5 mt-4">
            <Search size={15} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t('serverSettings.roles.search')}
              aria-label={t('serverSettings.roles.search')}
              className="h-10 w-full rounded-lg border border-line bg-bg-rail pl-9 pr-3 text-sm text-text-primary placeholder-text-muted outline-none focus:border-brand"
            />
          </div>

          {/* Each role is a card tinted with its colour when the member has it. */}
          <ul className="mt-3 min-h-0 flex-1 space-y-2 overflow-y-auto px-5 pb-4">
            {visible.map((r) => {
              const has = selectedRoleIds.includes(r.id)
              // Same checks as the server: the role, its permissions and who the member is.
              const blocked = roleAssignBlockReason(server, r, member, access, currentUser?.id)
              const editable = blocked === null
              const color = r.color ?? DEFAULT_ROLE_COLOR
              return (
                <li key={r.id}>
                  <label
                    className={`flex h-12 items-center gap-3 rounded-xl border px-3 text-sm transition-colors ${
                      editable ? 'cursor-pointer' : 'cursor-not-allowed opacity-50'
                    } ${has ? '' : 'border-line bg-bg-column hover:border-border'}`}
                    style={has ? { borderColor: `${color}80`, background: `${color}1F` } : undefined}
                    title={blocked ?? undefined}
                  >
                    <input
                      type="checkbox"
                      checked={has}
                      disabled={!editable || saving}
                      onChange={() => toggle(r.id)}
                      aria-label={r.name}
                      className="peer sr-only"
                    />
                    <span
                      className="flex size-8 shrink-0 items-center justify-center rounded-lg"
                      style={{ background: `${color}29` }}
                    >
                      <RoleIcon color={r.color} size={16} />
                    </span>
                    <span className="min-w-0 flex-1 truncate font-bold text-text-primary">{r.name}</span>
                    {!editable && <Lock size={14} className="shrink-0 text-text-muted" />}
                    {/* Switch look; the real control is the checkbox above. */}
                    <span
                      aria-hidden
                      className={`relative h-5 w-9 shrink-0 rounded-full transition-colors peer-focus-visible:ring-2 peer-focus-visible:ring-brand ${
                        has ? 'bg-success' : 'bg-border'
                      }`}
                    >
                      <span
                        className={`absolute top-0.5 left-0.5 size-4 rounded-full bg-white transition-transform ${has ? 'translate-x-4' : ''}`}
                      />
                    </span>
                  </label>
                </li>
              )
            })}
            {visible.length === 0 && (
              <li className="px-2 py-6 text-center text-sm text-text-muted">{t('serverSettings.roles.noneFound')}</li>
            )}
          </ul>

          <div className="flex items-center justify-between gap-3 border-t border-line bg-bg-column px-5 py-3">
            <span className="text-xs text-text-muted">
              {t('serverSettings.roles.ofTotal', { n: selectedRoleIds.filter((id) => roles.some((r) => r.id === id)).length, total: roles.length })}
            </span>
            <button
              type="button"
              onClick={handleSave}
              disabled={saving}
              className="flex h-9 items-center justify-center gap-1.5 rounded-lg bg-brand px-4 text-sm font-bold text-white hover:bg-brand-hover disabled:opacity-50 cursor-pointer"
            >
              {saving && <Loader2 size={14} className="animate-spin" />}
              {t('common.done')}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
