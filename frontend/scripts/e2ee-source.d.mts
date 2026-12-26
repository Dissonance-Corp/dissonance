/** The repository's `desktop-native/` folder. */
export const NATIVE: string
/** The built package: `frontend/src/e2ee/pkg`. */
export const PKG: string
/** Where the hash of the sources the package was built from is kept. */
export const HASH_FILE: string
export function sourceFiles(): string[]
export function sourceHash(): string
