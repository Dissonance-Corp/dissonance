import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, fireEvent, waitFor } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { WowArmoryModal } from './WowArmoryModal'
import { armorySlots, armoryQualityColor, parseArmoryCharacter, type ArmoryItem, type WowArmoryCharacter } from '@/lib/wowArmory'

const ICON = 'https://render.worldofwarcraft.com/forever-us/icons/56/1.jpg'

function item(over: Partial<ArmoryItem>): ArmoryItem {
  return {
    key: 'chest',
    slot: 'CHEST',
    slotName: 'Torso',
    id: 3283,
    name: 'Túnica Encadeada de Batalha',
    quality: 'UNCOMMON',
    icon: ICON,
    itemLevel: 13,
    itemLevelText: 'Nível do Item: 13',
    binding: 'Vincula-se quando equipado',
    type: 'Torso',
    subclass: 'Malha',
    armor: 129,
    weapon: null,
    stats: [{ text: '+2 Força', color: [255, 255, 255], equip: false }],
    spells: [],
    enchantments: [],
    requirement: 'Requer o Nível 8',
    durability: 'Durabilidade 28 / 70',
    sellPrice: { header: 'Preço de Venda:', gold: '0', silver: '2', copper: '95' },
    ...over,
  }
}

const character: WowArmoryCharacter = {
  name: 'Merma',
  surname: 'Coisa',
  level: 17,
  averageItemLevel: 9,
  race: 'Morto-vivo',
  raceEnum: 'UNDEAD',
  class: 'Guerreiro',
  classEnum: 'WARRIOR',
  faction: 'HORDE',
  factionName: 'Horda',
  guild: 'Hordem e Caos',
  ruleset: 'JxJ',
  updatedAt: '2026-11-07T10:00:00Z',
  url: 'https://worldofwarcraft.blizzard.com/pt-br/forever/us/armory/character/merma-coisa',
  render: {
    background: 'https://render.worldofwarcraft.com/bg.jpg',
    foreground: 'https://render.worldofwarcraft.com/fg.png',
    shadow: null,
  },
  items: [item({}), item({ key: 'back', slot: 'BACK', name: 'Capa Rara', quality: 'RARE' })],
  specs: [
    {
      id: 'arms',
      name: 'Armas',
      active: true,
      spentPoints: 6,
      icon: ICON,
      talents: [
        { id: 135489, name: 'Golpe Heroico Aprimorado', rank: 3, description: 'Reduz o custo de Raiva.', icon: ICON },
        { id: 135487, name: 'Dilacerar Aprimorado', rank: 3, description: null, icon: ICON },
      ],
    },
  ],
  professions: {
    primaries: [{ id: 186, name: 'Mineração', icon: ICON, description: 'Coleta minérios.', skill: 91, max: 150 }],
    secondaries: [{ id: 185, name: 'Culinária', icon: null, description: null, skill: 83, max: 150 }],
  },
  pvp: {
    honorableKills: 3,
    rank: 0,
    ratings: [
      { bracket: '2v2', rating: 1500, wins: 4, losses: 2 },
      { bracket: 'battlegrounds', rating: 0, wins: 0, losses: 0 },
    ],
  },
}

function renderModal() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <WowArmoryModal userId="u1" open onOpenChange={() => {}} />
    </QueryClientProvider>,
  )
}

describe('lib/wowArmory', () => {
  it('maps items to slots and puts loose rings/trinkets in the first free slot', () => {
    const slots = armorySlots([
      item({ slot: 'FINGER', name: 'A' }),
      item({ slot: 'FINGER', name: 'B' }),
      item({ slot: 'TRINKET_2', name: 'T' }),
    ])
    expect(slots.get('FINGER_1')?.name).toBe('A')
    expect(slots.get('FINGER_2')?.name).toBe('B')
    expect(slots.get('TRINKET_2')?.name).toBe('T')
    expect(slots.has('HEAD')).toBe(false)
  })

  it('uses the game quality colours and white for unknown', () => {
    expect(armoryQualityColor('EPIC')).toBe('#A335EE')
    expect(armoryQualityColor('rare')).toBe('#0070DD')
    expect(armoryQualityColor('???')).toBe('#FFFFFF')
  })

  it('fills in tabs data missing from an older cached response', () => {
    const parsed = parseArmoryCharacter({ name: 'A', level: 1 })
    expect(parsed?.specs).toEqual([])
    expect(parsed?.professions).toEqual({ primaries: [], secondaries: [] })
    expect(parsed?.pvp).toBeNull()
  })
})

describe('WowArmoryModal', () => {
  beforeEach(() => {
    // Radix (popper) measures with ResizeObserver, which jsdom lacks.
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    )
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('shows the header, the render, the slots and the equipped items', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify({ data: character }), { status: 200 })))
    renderModal()

    expect((await screen.findByTestId('armory-name')).textContent).toBe('Merma Coisa')
    expect(screen.getByTestId('armory-subtitle').textContent).toBe('Nível 17 Morto-vivo Guerreiro')
    expect(screen.getByTestId('armory-guild').textContent).toBe('<Hordem e Caos>')
    expect(screen.getByTestId('armory-ruleset').textContent).toBe('JxJ')
    expect(screen.getByTestId('armory-render').querySelector('img')?.getAttribute('src')).toBe(
      'https://render.worldofwarcraft.com/fg.png',
    )

    // equipped slot: name in the quality colour; empty slots stay as placeholders
    const chest = screen.getByTestId('armory-slot-CHEST')
    expect(chest.textContent).toContain('Túnica Encadeada de Batalha')
    expect(screen.getByTestId('armory-slot-BACK').textContent).toContain('Capa Rara')
    expect(screen.getByTestId('armory-slot-HEAD').querySelector('[role="img"]')).toBeTruthy()
    // sem arma à distância no personagem: o slot não aparece
    expect(screen.queryByTestId('armory-slot-RANGED')).toBeNull()
    expect(screen.getByTestId('armory-slot-MAIN_HAND')).toBeTruthy()

    const [url] = (fetch as unknown as ReturnType<typeof vi.fn>).mock.calls[0]
    expect(String(url)).toBe('/api/users/u1/wow-armory?locale=pt-BR')
  })

  it('opens the item tooltip with the game text on hover/focus', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify({ data: character }), { status: 200 })))
    renderModal()

    const chest = await screen.findByTestId('armory-slot-CHEST')
    fireEvent.focus(chest)

    const tip = await screen.findByTestId('armory-tooltip')
    expect(tip.textContent).toContain('Nível do Item: 13')
    expect(tip.textContent).toContain('Vincula-se quando equipado')
    expect(tip.textContent).toContain('129 de armadura')
    expect(tip.textContent).toContain('+2 Força')
    expect(tip.textContent).toContain('Durabilidade 28 / 70')
    expect(tip.textContent).toContain('Requer o Nível 8')
    expect(tip.textContent).toContain('2s')
    expect(tip.textContent).toContain('95c')
    expect(tip.textContent).not.toContain('0g')
  })

  it('switches between the tabs: talents, professions and PvP', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify({ data: character }), { status: 200 })))
    renderModal()
    await screen.findByTestId('armory-name')

    fireEvent.click(screen.getByTestId('armory-tab-talents'))
    expect(screen.queryByTestId('armory-slot-CHEST')).toBeNull()
    expect(screen.getByTestId('armory-spec-arms').textContent).toContain('6 pontos')
    const talent = screen.getByTestId('armory-talent-135489').textContent
    expect(talent).toContain('Golpe Heroico Aprimorado')
    expect(talent).toContain('Rank 3')
    expect(talent).toContain('Reduz o custo de Raiva.')

    fireEvent.click(screen.getByTestId('armory-tab-professions'))
    expect(screen.getAllByTestId('armory-profession')).toHaveLength(2)
    expect(screen.getByTestId('armory-professions').textContent).toContain('91/150')

    fireEvent.click(screen.getByTestId('armory-tab-pvp'))
    expect(screen.getByTestId('armory-pvp-hk').textContent).toBe('3')
    expect(screen.getByTestId('armory-pvp-2v2').textContent).toContain('1500')
    expect(screen.getByTestId('armory-pvp-2v2').textContent).toContain('Arena 2x2')

    fireEvent.click(screen.getByTestId('armory-tab-character'))
    expect(screen.getByTestId('armory-slot-CHEST')).toBeTruthy()
  })

  it('says so when the character has no talents', async () => {
    const specs = [{ ...character.specs[0], talents: [] }]
    vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify({ data: { ...character, specs } }), { status: 200 })))
    renderModal()
    await screen.findByTestId('armory-name')
    fireEvent.click(screen.getByTestId('armory-tab-talents'))
    expect(screen.getByTestId('armory-talents').textContent).toBe('Este personagem ainda não gastou pontos de talento.')
  })

  it('shows the loading screen with the WoW Forever icon and a percentage while the character loads', () => {
    vi.stubGlobal('fetch', vi.fn(() => new Promise<Response>(() => {})))
    renderModal()
    expect(screen.getByTestId('armory-loading')).toBeTruthy()
    expect(screen.getAllByTestId('wow-forever-icon')).toHaveLength(2)
    expect(screen.getByRole('progressbar').getAttribute('aria-valuenow')).toBeTruthy()
  })

  it('says so when the character is not found, and when the Armory is down', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response('{}', { status: 404 })))
    const first = renderModal()
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('Não foi possível acharmos esse personagem'))
    first.unmount()

    vi.stubGlobal('fetch', vi.fn(async () => new Response('{}', { status: 502 })))
    renderModal()
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('Armory da Blizzard não respondeu'))
  })
})
