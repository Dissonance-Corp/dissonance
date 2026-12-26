import { defineConfig } from 'vitest/config'
import react from '@vitejs/plugin-react'
import { resolve } from 'path'
import { i18nBundles } from './i18nBundles'

export default defineConfig({
  plugins: [react(), i18nBundles(resolve(__dirname, 'src/i18n/catalog'))],
  resolve: {
    alias: {
      '@': resolve(__dirname, './src'),
    },
  },
  test: {
    globals: true,
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    exclude: ['**/node_modules/**', '**/src/test/e2e/**'],
    coverage: {
      provider: 'v8',
      reporter: ['text', 'json', 'html'],
      exclude: [
          'node_modules/',
          'src/test/e2e/',
          '**/*.d.ts',
          '**/*.config.*',
          'playwright.config.ts',
        ],
    },
  },
})
