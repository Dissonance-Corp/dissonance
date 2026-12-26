/**
 * The frame of the pages between instances (docs/federation.md 7.4): arriving as a guest, being
 * sent to another instance, a guest session that ended. Same look as the password reset page.
 */

import type { ReactNode } from 'react'
import logoVetorizada from '@/images/logo_vetorizada.png'

const BG = '#1B1C20'
export const FEDERATION_BRAND = '#7667F5'
export const PRIMARY_BUTTON =
  'block w-full rounded-xl px-7 py-3.5 text-center text-base font-semibold text-white hover:opacity-90 cursor-pointer disabled:cursor-not-allowed disabled:opacity-50'
export const SECONDARY_BUTTON =
  'block w-full rounded-xl px-7 py-3.5 text-center text-base font-medium text-text-primary hover:opacity-90 cursor-pointer'

export function FederationFrame({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div data-fixed-dark className="flex min-h-[100dvh] flex-col items-center px-5 py-10 text-text-primary" style={{ backgroundColor: BG }}>
      <div className="mb-8 flex items-center gap-3">
        <img src={logoVetorizada} alt="" className="h-8 w-8 object-contain" />
        <span className="text-xl font-extrabold tracking-tight">Dissonance</span>
      </div>
      <div className="w-full max-w-md rounded-2xl border p-6" style={{ background: '#202127', borderColor: '#3C3F48' }}>
        <h1 className="mb-2 text-2xl font-bold break-words">{title}</h1>
        {children}
      </div>
    </div>
  )
}
