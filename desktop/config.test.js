'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const os = require('node:os')
const path = require('node:path')
const { DEFAULT_APP_URL, createUrlPolicy, isLocalFile } = require('./config')

test('default URL is the production domain and starts under /app/', () => {
  assert.equal(DEFAULT_APP_URL, 'https://www.dissonance.com.br')
  const policy = createUrlPolicy()
  assert.equal(policy.startUrl, 'https://www.dissonance.com.br/app/')
  assert.equal(policy.appOrigin, 'https://www.dissonance.com.br')
})

test('a custom URL (DISSONANCE_URL) replaces the default', () => {
  const policy = createUrlPolicy('http://localhost:5173')
  assert.equal(policy.startUrl, 'http://localhost:5173/app/')
  assert.equal(policy.appOrigin, 'http://localhost:5173')
})

test('navigation is limited to the app origin (Google sign-in uses the system browser)', () => {
  const policy = createUrlPolicy()
  assert.equal(policy.isAllowedNavigation('https://www.dissonance.com.br/app/servers/1'), true)
  assert.equal(policy.isAllowedNavigation('https://accounts.google.com/o/oauth2/v2/auth'), false)
  assert.equal(policy.isAllowedNavigation('http://accounts.google.com/'), false)
  assert.equal(policy.isAllowedNavigation('https://evil.example.com/'), false)
  assert.equal(policy.isAllowedNavigation('https://www.dissonance.com.br.evil.com/'), false)
  assert.equal(policy.isAllowedNavigation('http://www.dissonance.com.br/app/'), false)
  assert.equal(policy.isAllowedNavigation('not a url'), false)
})

test('isGoogleLogin matches only the app\'s own /auth/google link', () => {
  const policy = createUrlPolicy()
  assert.equal(policy.isGoogleLogin('https://www.dissonance.com.br/auth/google'), true)
  assert.equal(policy.isGoogleLogin('https://www.dissonance.com.br/auth/google/'), true)
  assert.equal(policy.isGoogleLogin('https://www.dissonance.com.br/auth/google?x=1'), true)
  assert.equal(policy.isGoogleLogin('https://www.dissonance.com.br/auth/google/callback?code=a'), false)
  assert.equal(policy.isGoogleLogin('https://www.dissonance.com.br/auth/desktop/google'), false)
  assert.equal(policy.isGoogleLogin('https://www.dissonance.com.br/app/'), false)
  assert.equal(policy.isGoogleLogin('https://evil.example.com/auth/google'), false)
  assert.equal(policy.isGoogleLogin('https://www.dissonance.com.br.evil.com/auth/google'), false)
  assert.equal(policy.isGoogleLogin('garbage'), false)
})

test('isAppOrigin only accepts the exact origin', () => {
  const policy = createUrlPolicy()
  assert.equal(policy.isAppOrigin('https://www.dissonance.com.br/app/'), true)
  assert.equal(policy.isAppOrigin('https://accounts.google.com/'), false)
  assert.equal(policy.isAppOrigin(''), false)
})

test('only http(s) links are opened externally', () => {
  const policy = createUrlPolicy()
  assert.equal(policy.isSafeExternal('https://example.com/a'), true)
  assert.equal(policy.isSafeExternal('http://example.com/a'), true)
  assert.equal(policy.isSafeExternal('file:///C:/Windows/System32/calc.exe'), false)
  assert.equal(policy.isSafeExternal('javascript:alert(1)'), false)
  assert.equal(policy.isSafeExternal('ms-msdt:/id'), false)
  assert.equal(policy.isSafeExternal('garbage'), false)
})

test('isTrustedSender accepts only the top frame of the app origin', () => {
  const policy = createUrlPolicy()
  const top = { url: 'https://www.dissonance.com.br/app/', parent: null }
  assert.equal(policy.isTrustedSender({ senderFrame: top }), true)
  assert.equal(policy.isTrustedSender({ senderFrame: { url: top.url, parent: top } }), false)
  assert.equal(policy.isTrustedSender({ senderFrame: { url: 'https://evil.example.com/', parent: null } }), false)
  assert.equal(policy.isTrustedSender({ senderFrame: { url: 'file:///C:/offline.html', parent: null } }), false)
  assert.equal(policy.isTrustedSender({ senderFrame: null }), false)
  assert.equal(policy.isTrustedSender({}), false)
  assert.equal(policy.isTrustedSender(undefined), false)
})

test('isLocalFile matches only the exact bundled page', () => {
  const { pathToFileURL } = require('node:url')
  const page = path.join(os.tmpdir(), 'dissonance', 'offline.html')
  assert.equal(isLocalFile(pathToFileURL(page).href, page), true)
  assert.equal(isLocalFile(pathToFileURL(path.join(os.tmpdir(), 'other.html')).href, page), false)
  assert.equal(isLocalFile('https://www.dissonance.com.br/offline.html', page), false)
  assert.equal(isLocalFile('not a url', page), false)
})


test('permissions are granted only to the app origin and only the allowed ones', () => {
  const policy = createUrlPolicy()
  const app = 'https://www.dissonance.com.br/app/'
  assert.equal(policy.isPermissionGranted('media', app), true)
  assert.equal(policy.isPermissionGranted('display-capture', app, 'https://www.dissonance.com.br'), true)
  assert.equal(policy.isPermissionGranted('clipboard-sanitized-write', app), true)
  assert.equal(policy.isPermissionGranted('geolocation', app), false)
  assert.equal(policy.isPermissionGranted('clipboard-read', app), false)
  assert.equal(policy.isPermissionGranted('media', 'https://evil.example.com/'), false)
  // an embedded foreign frame inside the app page is refused
  assert.equal(policy.isPermissionGranted('media', app, 'https://evil.example.com/'), false)
})

test('permissions are refused when no URL is known', () => {
  const policy = createUrlPolicy()
  assert.equal(policy.isPermissionGranted('media'), false)
  assert.equal(policy.isPermissionGranted('media', '', undefined, null), false)
})
