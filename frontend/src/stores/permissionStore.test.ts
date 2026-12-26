import { describe, it, expect, beforeEach } from 'vitest'
import { usePermissionStore } from '@/stores/permissionStore'
import { useVoiceStore } from '@/stores/voiceStore'
import { PERMISSIONS } from '@/lib/permissions'

describe('permissionStore', () => {
  beforeEach(() => {
    usePermissionStore.getState().reset()
    useVoiceStore.setState({
      activeServerId: null,
      canVideo: false,
      canSpeak: false,
      serverMuted: false,
    })
  })

  it('stores server permissions and queries them', () => {
    const store = usePermissionStore.getState()
    expect(store.getServerPermissions('s1')).toBe(0)
    expect(store.hasServerPermission('s1', PERMISSIONS.connectVoice)).toBe(false)

    store.setServerPermissions('s1', PERMISSIONS.connectVoice | PERMISSIONS.speakVoice, { skipNotices: true })

    expect(usePermissionStore.getState().getServerPermissions('s1')).toBe(
      PERMISSIONS.connectVoice | PERMISSIONS.speakVoice
    )
    expect(usePermissionStore.getState().hasServerPermission('s1', PERMISSIONS.connectVoice)).toBe(true)
    expect(usePermissionStore.getState().hasServerPermission('s1', PERMISSIONS.speakVoice)).toBe(true)
    expect(usePermissionStore.getState().hasServerPermission('s1', PERMISSIONS.video)).toBe(false)
    expect(usePermissionStore.getState().unlockedNotices).toEqual([])
  })

  it('generates unlock notices when new permissions are granted', () => {
    const store = usePermissionStore.getState()
    // Initial setup
    store.setServerPermissions('s1', PERMISSIONS.connectVoice, { skipNotices: true })
    expect(usePermissionStore.getState().unlockedNotices.length).toBe(0)

    // Grant video & soundboard permissions
    store.setServerPermissions('s1', PERMISSIONS.connectVoice | PERMISSIONS.video | PERMISSIONS.manageSounds)

    const notices = usePermissionStore.getState().unlockedNotices
    expect(notices.length).toBe(3) // video, live (both use video bit), manageSounds
    expect(notices.some((n) => n.featureKey === 'video')).toBe(true)
    expect(notices.some((n) => n.featureKey === 'live')).toBe(true)
    expect(notices.some((n) => n.featureKey === 'manageSounds')).toBe(true)
  })

  it('dismisses notices and remembers dismissed notice IDs', () => {
    const store = usePermissionStore.getState()
    store.setServerPermissions('s1', 0, { skipNotices: true })
    store.setServerPermissions('s1', PERMISSIONS.manageChannels)

    expect(usePermissionStore.getState().unlockedNotices.length).toBe(1)
    const noticeId = usePermissionStore.getState().unlockedNotices[0].id

    usePermissionStore.getState().dismissNotice(noticeId)
    expect(usePermissionStore.getState().unlockedNotices.length).toBe(0)

    // Revoking and re-granting the permission should not re-trigger dismissed notice in same session
    store.setServerPermissions('s1', 0, { skipNotices: true })
    store.setServerPermissions('s1', PERMISSIONS.manageChannels)
    expect(usePermissionStore.getState().unlockedNotices.length).toBe(0)
  })

  it('clears notices for a specific server', () => {
    const store = usePermissionStore.getState()
    store.setServerPermissions('s1', 0, { skipNotices: true })
    store.setServerPermissions('s2', 0, { skipNotices: true })

    store.setServerPermissions('s1', PERMISSIONS.manageRoles)
    store.setServerPermissions('s2', PERMISSIONS.manageServer)

    expect(usePermissionStore.getState().unlockedNotices.length).toBe(2)

    usePermissionStore.getState().clearNoticesForServer('s1')
    expect(usePermissionStore.getState().unlockedNotices.length).toBe(1)
    expect(usePermissionStore.getState().unlockedNotices[0].serverId).toBe('s2')
  })

  it('synchronizes voice permissions in real time if user is in a call on that server', () => {
    useVoiceStore.setState({
      activeServerId: 's1',
      canVideo: false,
      canSpeak: false,
      serverMuted: false,
    })

    const store = usePermissionStore.getState()
    store.setServerPermissions('s1', PERMISSIONS.connectVoice | PERMISSIONS.speakVoice | PERMISSIONS.video)

    expect(useVoiceStore.getState().canVideo).toBe(true)
    expect(useVoiceStore.getState().canSpeak).toBe(true)

    // Revoke video permission
    store.setServerPermissions('s1', PERMISSIONS.connectVoice | PERMISSIONS.speakVoice)
    expect(useVoiceStore.getState().canVideo).toBe(false)
    expect(useVoiceStore.getState().canSpeak).toBe(true)

    // If serverMuted is true, canSpeak stays false even with speakVoice permission
    useVoiceStore.setState({ serverMuted: true })
    store.setServerPermissions('s1', PERMISSIONS.connectVoice | PERMISSIONS.speakVoice)
    expect(useVoiceStore.getState().canSpeak).toBe(false)
  })
})
