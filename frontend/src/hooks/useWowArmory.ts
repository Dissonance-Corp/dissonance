import { useQuery } from '@tanstack/react-query'
import i18n from '@/i18n'
import { parseArmoryCharacter, type WowArmoryCharacter } from '@/lib/wowArmory'

async function fetchArmory(userId: string, characterKey?: string): Promise<WowArmoryCharacter> {
  const character = characterKey ? `&character=${encodeURIComponent(characterKey)}` : ''
  const res = await fetch(
    `/api/users/${encodeURIComponent(userId)}/wow-armory?locale=${encodeURIComponent(i18n.language)}${character}`,
    { credentials: 'include' },
  )
  if (!res.ok) throw Object.assign(new Error(`HTTP ${res.status}`), { status: res.status })
  const body = await res.json()
  const parsed = parseArmoryCharacter(body.data)
  if (!parsed) throw Object.assign(new Error('Unexpected Armory response'), { status: 502 })
  return parsed
}

/**
 * O personagem do Armory de `userId` (o `characterKey` da lista do perfil, ou o mais recente
 * se não vier); só busca quando `enabled` (o modal aberto).
 */
export function useWowArmory(userId: string, enabled: boolean, characterKey?: string) {
  return useQuery({
    queryKey: ['wow-armory', userId, characterKey ?? null, i18n.language],
    queryFn: () => fetchArmory(userId, characterKey),
    enabled,
    staleTime: 5 * 60_000,
    retry: false,
  })
}
