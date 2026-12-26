'use strict'

// Release guard used by the CI: the Git tag must be "desktop-v" + the version in
// package.json. The release workflow publishes to the server under the version taken
// from the tag, while the installer's latest.yml carries the package.json version: a
// mismatch would publish an update nobody can ever receive.

const TAG_PREFIX = 'desktop-v'

// MAJOR.MINOR.PATCH with an optional pre-release (1.2.3-beta.1). No "v", no build metadata.
const VERSION = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$/

/** { ok: true, version } or { ok: false, reason }. `ref` is a tag name or "refs/tags/<name>". */
function checkReleaseTag(ref, packageVersion) {
  const tag = String(ref || '').replace(/^refs\/tags\//, '')
  if (!tag.startsWith(TAG_PREFIX)) {
    return { ok: false, reason: `a tag "${tag}" não começa com "${TAG_PREFIX}"` }
  }
  const fromTag = tag.slice(TAG_PREFIX.length)
  if (!VERSION.test(fromTag)) {
    return { ok: false, reason: `"${fromTag}" não é uma versão válida (esperado ${TAG_PREFIX}1.2.3)` }
  }
  if (!VERSION.test(String(packageVersion))) {
    return { ok: false, reason: `a versão do package.json ("${packageVersion}") não é válida` }
  }
  if (fromTag !== packageVersion) {
    return {
      ok: false,
      reason: `a tag diz ${fromTag}, mas o package.json diz ${packageVersion}. Rode "npm version ${fromTag} --no-git-tag-version" em desktop/ e refaça a tag.`,
    }
  }
  return { ok: true, version: fromTag }
}

if (require.main === module) {
  const ref = process.argv[2] || process.env.GITHUB_REF_NAME
  const { version } = require('../package.json')
  const result = checkReleaseTag(ref, version)
  if (!result.ok) {
    console.error(`::error::${result.reason}`)
    process.exit(1)
  }
  console.log(`Tag ${ref} confere com o package.json (${result.version}).`)
}

module.exports = { TAG_PREFIX, checkReleaseTag }
