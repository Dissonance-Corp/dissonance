// Renders every icon of every client from the SVGs in this folder:
//
//     node design/logo/render.mjs
//
// Needs Google Chrome installed and the Playwright of frontend/ (`npm ci` there). The SVGs are the
// source; the PNG and .ico files are outputs, regenerated here rather than edited.

import { createRequire } from 'node:module'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const root = join(here, '..', '..')
const require = createRequire(join(root, 'frontend', 'package.json'))
const { chromium } = require('playwright')

const svg = (name) => `data:image/svg+xml;base64,${readFileSync(join(here, name)).toString('base64')}`
const TILE = svg('dissonance-icon.svg')
const FULL = svg('dissonance-icon-fullbleed.svg')
const FRONT = svg('android-foreground.svg')

const browser = await chromium.launch({ channel: 'chrome' })
const page = await (await browser.newContext({ deviceScaleFactor: 1 })).newPage()

/** One PNG: `src` drawn at `art` px in the middle of a `size` px transparent canvas. */
async function png(src, size, { art = size, round = false } = {}) {
  await page.setContent(
    `<html><body style="margin:0;background:transparent">
      <div id="c" style="width:${size}px;height:${size}px;display:grid;place-items:center">
        <img src="${src}" style="width:${art}px;height:${art}px;display:block;${round ? 'border-radius:50%;' : ''}">
      </div></body></html>`
  )
  await page.waitForFunction(() => document.querySelector('img').complete)
  return page.locator('#c').screenshot({ omitBackground: true })
}

/**
 * A PNG with no transparency (RGB, no alpha channel): `src` drawn at `art` px in the middle of a
 * `width`×`height` canvas filled with `background`. The App Store refuses an app icon with an alpha
 * channel, and a splash screen fills the whole screen.
 */
async function opaque(src, width, height, { art, background }) {
  await page.setContent(
    `<html><body style="margin:0">
      <div id="c" style="width:${width}px;height:${height}px;display:grid;place-items:center;background:${background}">
        <img src="${src}" style="width:${art}px;height:${art}px;display:block">
      </div></body></html>`
  )
  await page.waitForFunction(() => document.querySelector('img').complete)
  return page.locator('#c').screenshot()
}

// Behind the splash screens: the apps' `backgroundColor` (mobile/capacitor.config.ts).
const SPLASH = '#1B1C20'

function save(path, bytes) {
  const full = join(root, path)
  mkdirSync(dirname(full), { recursive: true })
  writeFileSync(full, bytes)
  console.log(path)
}

/** A Windows .ico holding PNG images (Vista and later read them). */
function ico(images) {
  const header = Buffer.alloc(6 + images.length * 16)
  header.writeUInt16LE(0, 0)
  header.writeUInt16LE(1, 2)
  header.writeUInt16LE(images.length, 4)
  let offset = header.length
  images.forEach(({ size, data }, i) => {
    const e = 6 + i * 16
    header.writeUInt8(size >= 256 ? 0 : size, e)
    header.writeUInt8(size >= 256 ? 0 : size, e + 1)
    header.writeUInt16LE(1, e + 4)
    header.writeUInt16LE(32, e + 6)
    header.writeUInt32LE(data.length, e + 8)
    header.writeUInt32LE(offset, e + 12)
    offset += data.length
  })
  return Buffer.concat([header, ...images.map((i) => i.data)])
}

// Web (frontend/public is served at /app/, frontend/src/images is bundled).
copyFileSync(join(here, 'dissonance-icon.svg'), join(root, 'frontend/public/favicon.svg'))
console.log('frontend/public/favicon.svg')
save('frontend/public/favicon.png', await png(TILE, 64))
save('frontend/public/logo_vetorizada.png', await png(TILE, 512))
save('frontend/src/images/logo_vetorizada.png', await png(TILE, 512))
save('frontend/public/icon-192.png', await png(TILE, 192))
save('frontend/public/icon-512.png', await png(TILE, 512))
save('frontend/public/icon-maskable-512.png', await png(FULL, 512))
save('frontend/public/apple-touch-icon.png', await png(FULL, 180))

// Native desktop app (Rust): window, tray, notifications, Linux packages, Windows .ico.
const sizes = [16, 24, 32, 48, 64, 128, 256, 512]
const native = {}
for (const s of sizes) {
  native[s] = await png(TILE, s)
  save(`desktop-native/assets/icon-${s}.png`, native[s])
}
save('desktop-native/assets/icon.ico', ico([16, 24, 32, 48, 64, 128, 256].map((s) => ({ size: s, data: native[s] }))))
// macOS .icns (packaging/package.sh): Apple's grid leaves a margin around the tile (824 of 1024).
save('desktop-native/assets/icon.png', await png(TILE, 1024, { art: 824 }))

// Electron app and the Cast receiver on the TV.
save('desktop/build/icon.png', await png(TILE, 1024))
save('cast-receiver/receiver/logo.png', await png(TILE, 512))

// Android and iOS: sources for @capacitor/assets, the launcher icons themselves, and the splash
// screens (before these were drawn here, both apps showed Capacitor's own template picture).
save('mobile/assets/icon-only.png', await png(FULL, 1024))
save('mobile/assets/icon-foreground.png', await png(FRONT, 1024))
const res = 'mobile/android/app/src/main/res'
for (const [density, s] of Object.entries({ ldpi: 36, mdpi: 48, hdpi: 72, xhdpi: 96, xxhdpi: 144, xxxhdpi: 192 })) {
  save(`${res}/mipmap-${density}/ic_launcher.png`, await png(TILE, s))
  save(`${res}/mipmap-${density}/ic_launcher_round.png`, await png(FULL, s, { round: true }))
  save(`${res}/mipmap-${density}/ic_launcher_foreground.png`, await png(FRONT, s))
}
// Android splash (the launch theme's background, `drawable*/splash.png`): the tile at 96 dp in the
// middle, in each orientation and density; `drawable/` is the mdpi fallback.
const SPLASH_DP = { mdpi: 1, hdpi: 1.5, xhdpi: 2, xxhdpi: 3, xxxhdpi: 4 }
const SPLASH_PX = { mdpi: [320, 480], hdpi: [480, 800], xhdpi: [720, 1280], xxhdpi: [960, 1600], xxxhdpi: [1280, 1920] }
for (const [density, scale] of Object.entries(SPLASH_DP)) {
  const [w, h] = SPLASH_PX[density]
  const art = 96 * scale
  save(`${res}/drawable-port-${density}/splash.png`, await opaque(TILE, w, h, { art, background: SPLASH }))
  save(`${res}/drawable-land-${density}/splash.png`, await opaque(TILE, h, w, { art, background: SPLASH }))
}
save(`${res}/drawable/splash.png`, await opaque(TILE, 480, 320, { art: 96, background: SPLASH }))

// iPhone and iPad: one 1024 px icon, full bleed and opaque (iOS rounds the corners itself), and the
// launch screen's picture, which the storyboard scales to fill the screen (so the tile stays small
// and in the middle, the part every screen shape keeps).
const ios = 'mobile/ios/App/App/Assets.xcassets'
save(`${ios}/AppIcon.appiconset/AppIcon-512@2x.png`, await opaque(FULL, 1024, 1024, { art: 1024, background: '#5B4BE3' }))
const splash = await opaque(TILE, 2732, 2732, { art: 480, background: SPLASH })
for (const name of ['splash-2732x2732.png', 'splash-2732x2732-1.png', 'splash-2732x2732-2.png']) {
  save(`${ios}/Splash.imageset/${name}`, splash)
}

await browser.close()
