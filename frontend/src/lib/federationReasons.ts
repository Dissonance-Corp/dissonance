/**
 * Federation (docs/federation.md): the reasons the server gives (an error code, or a peer's last
 * error) in words. The native app has the same rule in `views/admin.rs` (`federation_reason`).
 */

/** A reason the server gave (an error code or a peer's last error), in words when we know it. */
export function federationReason(t: (key: string) => string, exists: (key: string) => boolean, code: string | null | undefined) {
  if (!code) return ''
  // Network failures come as the atom's name (nxdomain, econnrefused, timeout…): one sentence.
  const key = `admin.federation.error.${code}`
  if (exists(key)) return t(key)
  if (/^(nxdomain|econnrefused|timeout|closed|private_address|insecure|ehostunreach|enetunreach|http_5\d\d)$/.test(code) || code.startsWith('%'))
    return t('admin.federation.error.unreachable')
  return code
}
