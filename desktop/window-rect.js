'use strict'

const { spawn: nodeSpawn } = require('node:child_process')

// Windows only. A long-lived PowerShell reads one window handle (HWND) per line and answers
// one line (see `parseRectLine` in overlay-geometry.js). The script travels as -EncodedCommand
// because the app's own files live inside app.asar, which PowerShell cannot read.
// Sizes are physical pixels (the process is DPI aware); the caller converts to DIPs.
const SCRIPT = `
$ErrorActionPreference = 'SilentlyContinue'
Add-Type -Namespace W -Name N -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool IsWindow(System.IntPtr h); [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool IsIconic(System.IntPtr h); [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr h, out RECT r); [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool GetClientRect(System.IntPtr h, out RECT r); [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool ClientToScreen(System.IntPtr h, ref PT p); [System.Runtime.InteropServices.DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(System.IntPtr h, int a, out RECT r, int s); [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; } [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)] public struct PT { public int X, Y; }'
[void][W.N]::SetProcessDPIAware()
while ($true) {
  $line = [Console]::In.ReadLine()
  if ($line -eq $null) { break }
  $n = [int64]0
  if (-not [int64]::TryParse($line.Trim(), [ref]$n)) { [Console]::Out.WriteLine('gone'); continue }
  $h = [IntPtr]$n
  if (-not [W.N]::IsWindow($h)) { [Console]::Out.WriteLine('gone'); continue }
  if ([W.N]::IsIconic($h)) { [Console]::Out.WriteLine('iconic'); continue }
  $win = New-Object W.N+RECT
  $frame = New-Object W.N+RECT
  $cli = New-Object W.N+RECT
  $pt = New-Object W.N+PT
  [void][W.N]::GetWindowRect($h, [ref]$win)
  if ([W.N]::DwmGetWindowAttribute($h, 9, [ref]$frame, 16) -ne 0) { $frame = $win }
  [void][W.N]::GetClientRect($h, [ref]$cli)
  [void][W.N]::ClientToScreen($h, [ref]$pt)
  [Console]::Out.WriteLine(('rect {0},{1},{2},{3} {4},{5},{6},{7}' -f $pt.X, $pt.Y, ($pt.X + $cli.R), ($pt.Y + $cli.B), $frame.L, $frame.T, $frame.R, $frame.B))
}
`

const ANSWER_TIMEOUT_MS = 2000

/**
 * Asks where a window is. `query(hwnd)` resolves to the helper's answer line, or null when
 * the helper is unavailable or too slow. The helper starts on the first question and
 * stops with `stop()`. Questions are answered in order, one line each.
 */
function createWindowTracker({ spawn = nodeSpawn, platform = process.platform } = {}) {
  let child = null
  let buffer = ''
  const waiting = [] // { resolve, timer }

  const settle = (line) => {
    const next = waiting.shift()
    if (!next) return
    clearTimeout(next.timer)
    next.resolve(line)
  }

  const reset = () => {
    child = null
    buffer = ''
    while (waiting.length) settle(null)
  }

  function ensureStarted() {
    if (child) return child
    const encoded = Buffer.from(SCRIPT, 'utf16le').toString('base64')
    const started = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-EncodedCommand', encoded], {
      windowsHide: true,
      stdio: ['pipe', 'pipe', 'ignore'],
    })
    child = started
    started.stdout.setEncoding('utf8')
    started.stdout.on('data', (chunk) => {
      buffer += chunk
      let end
      while ((end = buffer.indexOf('\n')) >= 0) {
        const line = buffer.slice(0, end).trim()
        buffer = buffer.slice(end + 1)
        if (line) settle(line)
      }
    })
    started.stdin.on('error', () => {})
    started.on('error', () => child === started && reset())
    started.on('exit', () => child === started && reset())
    return started
  }

  return {
    query(hwnd) {
      if (platform !== 'win32' || !/^\d{1,20}$/.test(String(hwnd))) return Promise.resolve(null)
      return new Promise((resolve) => {
        const entry = { resolve, timer: null }
        // A late answer still belongs to this question, so the entry stays queued.
        entry.timer = setTimeout(() => resolve(null), ANSWER_TIMEOUT_MS)
        waiting.push(entry)
        try {
          ensureStarted().stdin.write(`${hwnd}\n`)
        } catch {
          reset()
        }
      })
    },
    stop() {
      const running = child
      reset()
      if (running) {
        try {
          running.stdin.end()
          running.kill()
        } catch {
          // already gone
        }
      }
    },
  }
}

module.exports = { createWindowTracker, ANSWER_TIMEOUT_MS }
