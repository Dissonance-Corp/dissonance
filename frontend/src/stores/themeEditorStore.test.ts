import { describe, expect, it } from 'vitest'
import { useThemeEditorStore } from './themeEditorStore'
import { useThemeStore } from './themeStore'
import { draftFromSource } from '@/theme/drafts'

describe('theme editor', () => {
  it('keeps the elements’ own colors across generations; reset makes them follow their role again', () => {
    const editor = useThemeEditorStore.getState()
    editor.start(draftFromSource('dark', { hue: 245, chroma: 0.03, accentHue: 215, accentChroma: 0.13 }, 'Teste'))
    editor.setColor('el-send', '#f04747')
    editor.setColor('text-muted', '#35c98a')
    editor.generate({ hue: 160 })
    let d = useThemeEditorStore.getState().draft!
    expect(d.colors['el-send']).toBe('#F04747')
    expect(d.colors['text-muted']).toBe('#35C98A')

    editor.resetColor('el-send')
    d = useThemeEditorStore.getState().draft!
    expect(d.colors['el-send']).toBeUndefined()
    // A new base drops what was changed by hand for the other one, but not the elements.
    editor.setColor('el-mine', '#F4B942')
    editor.generate({}, 'light')
    d = useThemeEditorStore.getState().draft!
    expect(d.colors['el-mine']).toBe('#F4B942')
    expect(d.colors['text-muted']).not.toBe('#35C98A')
  })

  it('shows the draft’s font live and clears it on close', () => {
    const editor = useThemeEditorStore.getState()
    editor.start(draftFromSource('dark', { hue: 10, chroma: 0.02, accentHue: 40, accentChroma: 0.15 }, 'Fonte'))
    editor.patch({ font: 'nunito' })
    expect(useThemeStore.getState().preview?.font).toBe('nunito')
    expect(document.documentElement.style.getPropertyValue('--font-ui')).toContain('Nunito')
    editor.close()
    expect(useThemeStore.getState().preview).toBeNull()
    expect(document.documentElement.style.getPropertyValue('--font-ui')).toBe('')
  })
})
