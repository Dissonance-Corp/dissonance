import fs from 'node:fs'
import path from 'node:path'
import type { Plugin, ViteDevServer } from 'vite'

/**
 * One translation file per language, made from the catalogs at build time.
 *
 * The catalogs (`src/i18n/catalog/<area>.json`) keep each key's text in every language,
 * which is the right shape for writing them and for the native app, but loading them as they
 * are sends all nine languages to every browser (~800 KB) to show one. This plugin answers
 * `virtual:i18n/<code>` with that language's texts only (`{key: text}`), so the app loads
 * the language in use, plus English as the fallback.
 */
const PREFIX = 'virtual:i18n/'

export function i18nBundles(catalogDir: string): Plugin {
  const files = () =>
    fs
      .readdirSync(catalogDir)
      .filter((f) => f.endsWith('.json'))
      .sort()
      .map((f) => path.join(catalogDir, f))
  let server: ViteDevServer | undefined

  return {
    name: 'dissonance-i18n-bundles',
    resolveId(id) {
      if (id.startsWith(PREFIX)) return '\0' + id
    },
    load(id) {
      if (!id.startsWith('\0' + PREFIX)) return
      const code = id.slice(PREFIX.length + 1)
      const texts: Record<string, string> = {}
      for (const file of files()) {
        this.addWatchFile(file)
        const catalog = JSON.parse(fs.readFileSync(file, 'utf8')) as Record<string, Record<string, string>>
        for (const [key, byLanguage] of Object.entries(catalog)) {
          const text = byLanguage[code]
          if (text) texts[key] = text
        }
      }
      return `export default ${JSON.stringify(texts)}`
    },
    configureServer(s) {
      server = s
      // Editing a catalog in dev: the language files are made again and the page reloads.
      s.watcher.add(catalogDir)
      s.watcher.on('change', (file) => {
        if (!file.startsWith(catalogDir) || !server) return
        for (const mod of server.moduleGraph.idToModuleMap.values()) {
          if (mod.id?.startsWith('\0' + PREFIX)) server.moduleGraph.invalidateModule(mod)
        }
        server.ws.send({ type: 'full-reload' })
      })
    },
  }
}
