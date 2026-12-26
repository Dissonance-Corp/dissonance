import { afterEach, describe, expect, it } from 'vitest'
import { enterTakesComposer } from './enterToComposer'

const enter = (init: KeyboardEventInit = {}) => new KeyboardEvent('keydown', { key: 'Enter', ...init })

describe('enterTakesComposer', () => {
  afterEach(() => {
    document.body.innerHTML = ''
  })

  it('takes a bare Enter when nothing has the focus', () => {
    expect(enterTakesComposer(enter())).toBe(true)
  })

  it('leaves other keys, modifiers and repeats alone', () => {
    expect(enterTakesComposer(new KeyboardEvent('keydown', { key: 'a' }))).toBe(false)
    expect(enterTakesComposer(enter({ shiftKey: true }))).toBe(false)
    expect(enterTakesComposer(enter({ ctrlKey: true }))).toBe(false)
    expect(enterTakesComposer(enter({ repeat: true }))).toBe(false)
  })

  it('leaves Enter to a focused field or button', () => {
    document.body.innerHTML = '<input id="f" /><button id="b">ok</button>'
    ;(document.getElementById('f') as HTMLInputElement).focus()
    expect(enterTakesComposer(enter())).toBe(false)
    ;(document.getElementById('b') as HTMLButtonElement).focus()
    expect(enterTakesComposer(enter())).toBe(false)
  })

  it('does nothing while a dialog or menu is open', () => {
    document.body.innerHTML = '<div role="dialog"></div>'
    expect(enterTakesComposer(enter())).toBe(false)
    document.body.innerHTML = '<div role="menu"></div>'
    expect(enterTakesComposer(enter())).toBe(false)
  })
})
