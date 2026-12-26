'use strict'

// Remembers window size/position between runs. No Electron imports: the caller
// passes the file path and the current display work areas.
const fs = require('node:fs')
const path = require('node:path')

const DEFAULT_STATE = { width: 1280, height: 800 }
const MIN_WIDTH = 900
const MIN_HEIGHT = 600

function isFiniteNumber(value) {
  return typeof value === 'number' && Number.isFinite(value)
}

/** Reads the saved state; any missing, corrupt or out-of-range file yields the defaults. */
function loadWindowState(file) {
  try {
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'))
    const state = {
      width: isFiniteNumber(raw.width) ? Math.max(MIN_WIDTH, Math.round(raw.width)) : DEFAULT_STATE.width,
      height: isFiniteNumber(raw.height) ? Math.max(MIN_HEIGHT, Math.round(raw.height)) : DEFAULT_STATE.height,
      isMaximized: raw.isMaximized === true,
    }
    if (isFiniteNumber(raw.x) && isFiniteNumber(raw.y)) {
      state.x = Math.round(raw.x)
      state.y = Math.round(raw.y)
    }
    return state
  } catch {
    return { ...DEFAULT_STATE, isMaximized: false }
  }
}

/** Atomic write (temp file + rename) so a crash never leaves a half-written file. */
function saveWindowState(file, state) {
  try {
    fs.mkdirSync(path.dirname(file), { recursive: true })
    const tmp = `${file}.tmp`
    fs.writeFileSync(tmp, JSON.stringify(state))
    fs.renameSync(tmp, file)
    return true
  } catch {
    return false
  }
}

function overlaps(bounds, area) {
  const overlapX = Math.min(bounds.x + bounds.width, area.x + area.width) - Math.max(bounds.x, area.x)
  const overlapY = Math.min(bounds.y + bounds.height, area.y + area.height) - Math.max(bounds.y, area.y)
  // Require a usable strip of the window on screen so the title bar can still be grabbed.
  return overlapX >= 100 && overlapY >= 50
}

/**
 * Returns the saved position only if the window would still be visible on one of
 * the current displays (a monitor may have been unplugged); otherwise the
 * position is dropped and the OS centres the window.
 */
function resolveBounds(state, workAreas) {
  const bounds = { width: state.width, height: state.height }
  if (isFiniteNumber(state.x) && isFiniteNumber(state.y)) {
    const candidate = { x: state.x, y: state.y, width: state.width, height: state.height }
    if (workAreas.some((area) => overlaps(candidate, area))) {
      bounds.x = state.x
      bounds.y = state.y
    }
  }
  return bounds
}

module.exports = { DEFAULT_STATE, MIN_WIDTH, MIN_HEIGHT, loadWindowState, saveWindowState, resolveBounds }
