// Draws the World of Warcraft card's pictures, all our own: the game's badge, the two factions'
// crests and the icons of the Armory's empty slots. Both clients bake in the PNGs it writes.
//
//   node scripts/make-wow-icons.mjs        (needs Chrome)

import { fileURLToPath } from 'node:url'
import { chromium } from '@playwright/test'
import { Footprints, Gem, Hand, Shield, Shirt, Sun, Sword, Swords } from 'lucide-react'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'

const out = (name) => fileURLToPath(new URL(`../src/images/${name}`, import.meta.url))
const lucide = (icon, color, x, y, size, strokeWidth = 2) =>
  renderToStaticMarkup(createElement(icon, { color, x, y, width: size, height: size, strokeWidth }))
const svg = (w, h, body) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}">${body}</svg>`
const fill = (id, from, to) =>
  `<radialGradient id="${id}" cx=".4" cy=".3" r=".8"><stop stop-color="${from}"/><stop offset="1" stop-color="${to}"/></radialGradient>`

const badge = svg(
  128,
  128,
  `${fill('b', '#5CC4EA', '#14507A')}<circle cx="64" cy="64" r="58" fill="url(#b)" stroke="#D9B45A" stroke-width="6"/>${lucide(Swords, '#FFF6DC', 30, 30, 68)}`,
)
// The same emblems as the Fortress theme's banners.
const crest = (icon, color, from, to) => svg(96, 96, `${fill('c', from, to)}<rect width="96" height="96" fill="url(#c)"/>${lucide(icon, color, 18, 18, 60)}`)

const pieces = (...paths) => paths.map((d) => `<path d="${d}"/>`).join('')
// Top to bottom, the order both clients count in (`armoryEmptyIconIndex`, `empty_icon_index`).
const slots = [
  /* head */ pieces('M5 20v-9a7 7 0 0 1 14 0v9h-4v-6H9v6z', 'M12 4v6'),
  /* neck */ pieces('M5 3c0 7 3 11 7 11s7-4 7-11', 'm12 14 2.5 3.5L12 21l-2.5-3.5z'),
  /* shoulder */ pieces('M3 17C3 10 7 6 12 6s9 4 9 11z', 'M7 17c.4-4 2.3-6.5 5-6.5s4.6 2.5 5 6.5'),
  /* back, chest */ pieces('M7 3c1 2 3 3 5 3s4-1 5-3l3 2-1 6v8c-2 1.3-4.5 2-7 2s-5-.7-7-2v-8L4 5z', 'M12 6v15'),
  /* tabard */ pieces('M8 3h8l1 15-5 3-5-3z', 'M12 8v6', 'M9.5 11h5'),
  /* shirt */ Shirt,
  /* wrist */ pieces('M6 4h12l-2 16H8z', 'M6.5 8h11', 'M7.5 16h9'),
  /* hands */ Hand,
  /* waist */ pieces('M9 9H2v6h7', 'M15 9h7v6h-7', 'M9 7h6v10H9z', 'M12 12h3'),
  /* legs */ pieces('M6 3h12l1 18h-5l-2-11-2 11H5z', 'M6 7h12'),
  /* feet */ Footprints,
  /* finger */ pieces('M12 21a6 6 0 1 0 0-12 6 6 0 0 0 0 12z', 'm12 8.5-3-3L10.5 3h3L15 5.5z'),
  /* trinket */ Gem,
  /* main hand, ranged */ Sword,
  /* off hand */ Shield,
]
const SLOT = 56
const sprite = svg(
  SLOT,
  SLOT * slots.length,
  slots
    .map((s, i) =>
      typeof s === 'string'
        ? `<svg x="12" y="${i * SLOT + 12}" width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="#6B6F78" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">${s}</svg>`
        : lucide(s, '#6B6F78', 12, i * SLOT + 12, 32, 1.5),
    )
    .join(''),
)

const browser = await chromium.launch({ channel: 'chrome' })
const page = await browser.newPage({ deviceScaleFactor: 2 })
for (const [name, markup] of [
  ['wow_badge.png', badge],
  ['faction_horde.png', crest(Swords, '#F3E3C8', '#B3261C', '#4A0A06')],
  ['faction_alliance.png', crest(Sun, '#F0C24B', '#2C5BA8', '#0E2148')],
  ['armory_slots.png', sprite],
]) {
  await page.setContent(`<style>body{margin:0}svg{display:block}</style>${markup}`)
  await page.locator('svg').first().screenshot({ path: out(name), omitBackground: true })
  console.log(name)
}
await browser.close()
