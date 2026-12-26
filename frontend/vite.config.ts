import { defineConfig, type Plugin } from 'vite'
import react from '@vitejs/plugin-react'
import { resolve } from 'path'
import { i18nBundles } from './i18nBundles'

// The proxy target is the backend service name inside the Docker network.
// When running outside Docker (host dev), falls back to localhost:4000.
const BACKEND = process.env.VITE_API_URL ?? 'http://localhost:4000'
const LIVEKIT = process.env.VITE_LIVEKIT_BACKEND ?? 'http://livekit:7880'

// The app is served under /app/; the domain root is the front page (home.html, built into /app/).
const BASE = '/app/'
// Backend paths proxied below stay at the root (OAuth redirect URI, stored /uploads URLs).
const ROOT_PASSTHROUGH = /^\/(api|auth|socket|uploads|rtc)(\/|\?|$)/

/** Answers 404 for anything outside /app/ (Vite would otherwise show a "did you mean /app/" page). */
function onlyUnderBase(): Plugin {
  return {
    name: 'dissonance-only-under-base',
    configureServer(server) {
      // Registered before Vite's own middlewares, so it also runs before the proxy.
      server.middlewares.use((req, res, next) => {
        const url = req.url ?? '/'
        // The front page, as Caddy serves it in production (Caddyfile).
        if (url === '/' || url.startsWith('/?')) {
          req.url = BASE + 'home.html' + url.slice(1)
          return next()
        }
        if (url.startsWith(BASE) || ROOT_PASSTHROUGH.test(url)) return next()
        if (url === '/app' || url.startsWith('/app?')) {
          res.writeHead(301, { Location: BASE + url.slice('/app'.length) })
          return res.end()
        }
        res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' })
        res.end('Not found')
      })
    },
  }
}

// Production serves the static build through Caddy (frontend/Caddyfile, compose.prod.yaml), which
// repeats the proxy rules below: change them in both places. This dev server can still be run
// behind HTTPS (a staging box), and its live-reload socket must not exist there: when a phone goes
// to the background or locks, the socket drops, and on coming back the Vite client calls
// location.reload(), which wipes the page, the voice call included. HTTPS FRONTEND_URL means
// "production"; local development stays on http.
const PRODUCTION = (process.env.FRONTEND_URL ?? '').startsWith('https://')

// https://vitejs.dev/config/
export default defineConfig({
  base: BASE,
  plugins: [react(), onlyUnderBase(), i18nBundles(resolve(__dirname, 'src/i18n/catalog'))],
  build: {
    rollupOptions: {
      // The app, and the front page served at the domain root.
      input: { main: resolve(__dirname, 'index.html'), home: resolve(__dirname, 'home.html') },
      output: {
        // Libraries live in their own files: a deploy changes the app code, not these, so the
        // browser keeps them cached (Caddy serves /assets/ as immutable) and only re-downloads
        // the app chunk. They also download in parallel.
        manualChunks(id) {
          if (!id.includes('node_modules')) return
          // Camera blur (@livekit/track-processors, MediaPipe) loads on its own when turned on.
          if (/node_modules\/(@livekit\/track-processors|@mediapipe)\//.test(id)) return
          if (/node_modules\/(livekit-client|@livekit)\//.test(id)) return 'vendor-livekit'
          if (/node_modules\/(react|react-dom|react-router|react-router-dom|scheduler)\//.test(id)) return 'vendor-react'
        },
      },
    },
  },
  resolve: {
    alias: {
      '@': resolve(__dirname, './src'),
    },
  },
  // The encryption worker (src/e2ee/worker.ts) is a module: it imports the WebAssembly
  // package, which finds its .wasm file next to itself.
  worker: { format: 'es' },
  server: {
    // `hmr: false` is not enough: the socket stays up and the client still reloads on reconnect.
    ...(PRODUCTION ? { ws: false as const } : {}),
    host: '0.0.0.0',
    port: 5173,
    allowedHosts: true,
    watch: {
      // Use polling on Docker/WSL2 where inotify does not propagate host changes
      usePolling: true,
      interval: 300,
    },
    proxy: {
      // Static uploaded files proxied to Phoenix backend
      '/uploads': {
        target: BACKEND,
        changeOrigin: true,
        secure: false,
        xfwd: true,
      },
      // OAuth routes proxied to Phoenix backend
      '/auth': {
        target: BACKEND,
        changeOrigin: true,
        secure: false,
        xfwd: true,
      },
      // All /api requests are proxied to the Phoenix backend.
      // changeOrigin: true rewrites the Host header to match the target,
      // which is required for Phoenix to accept the request.
      '/api': {
        target: BACKEND,
        changeOrigin: true,
        secure: false,
        xfwd: true,
      },
      // WebSocket for Phoenix Channels
      '/socket': {
        target: BACKEND,
        ws: true,
        changeOrigin: true,
        secure: false,
        xfwd: true,
      },
      // LiveKit WebRTC signaling WebSocket
      '/rtc': {
        target: LIVEKIT,
        ws: true,
        changeOrigin: true,
        secure: false,
        xfwd: true,
      },
    },
  },
})
