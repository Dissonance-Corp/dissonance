/// <reference types="vite/client" />

/** One language's texts, made from the catalogs at build time (`i18nBundles.ts`). */
declare module 'virtual:i18n/*' {
  const texts: Record<string, string>
  export default texts
}

interface ImportMetaEnv {
  readonly VITE_API_URL: string
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}

interface Window {
  /** Older Safari's prefixed AudioContext. */
  webkitAudioContext?: typeof AudioContext
}
