import '@testing-library/jest-dom'
import { cleanup } from '@testing-library/react'
import { afterEach, beforeEach } from 'vitest'
import i18n, { loadLanguage } from '@/i18n'
import { LANGUAGES } from '@/i18n/languages'

// Tests switch languages freely: every language is in before any test runs.
await Promise.all(LANGUAGES.map((l) => loadLanguage(l.code)))

// Tests read the app's original (Portuguese) texts, whatever the machine's language.
void i18n.changeLanguage('pt-BR')

function createMemoryStorage() {
  const data = new Map<string, string>()
  return {
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, String(v)),
    removeItem: (k: string) => void data.delete(k),
    clear: () => data.clear(),
    get length() {
      return data.size
    },
    key: (i: number) => Array.from(data.keys())[i] ?? null,
  }
}

const memoryStorage = createMemoryStorage()
Object.defineProperty(globalThis, 'localStorage', { value: memoryStorage, configurable: true, writable: true })
if (typeof window !== 'undefined') {
  Object.defineProperty(window, 'localStorage', { value: memoryStorage, configurable: true, writable: true })
}

if (typeof window !== 'undefined' && !window.ResizeObserver) {
  window.ResizeObserver = class ResizeObserver {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
}

beforeEach(() => {
  memoryStorage.clear()
})

afterEach(() => {
  cleanup()
})
