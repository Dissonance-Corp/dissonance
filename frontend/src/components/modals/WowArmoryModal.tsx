import { useEffect, useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import * as Tooltip from '@radix-ui/react-tooltip'
import { RefreshCw, Swords, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { WowFactionIcon, WOW_GOLD } from '@/components/wow/WowIcons'
import emptySlotsSprite from '@/images/armory_slots.png'
import { WowArmoryLoading } from '@/components/modals/WowArmoryLoading'
import { PvpTab, ProfessionsTab, TalentsTab } from '@/components/modals/WowArmoryTabs'
import { useWowArmory } from '@/hooks/useWowArmory'
import { wowClassStyle } from '@/lib/wowCharacter'
import {
  ARMORY_BOTTOM,
  ARMORY_EMPTY_ICON_COUNT,
  armoryEmptyIconIndex,
  ARMORY_LEFT,
  ARMORY_RIGHT,
  armoryQualityColor,
  armorySlots,
  type ArmoryItem,
  type WowArmoryCharacter,
} from '@/lib/wowArmory'

/**
 * "Mais detalhes" do personagem de WoW: o visual do Armory oficial da Blizzard. O fundo da raça, o
 * personagem vestido no meio, os itens dos dois lados com a cor da raridade e o tooltip do item
 * ao passar o mouse (ou tocar). Tudo vem do servidor, que lê o Armory (ver `Dissonance.WowArmory`).
 */
export function WowArmoryModal({
  userId,
  characterKey,
  open,
  onOpenChange,
}: {
  userId: string
  /** Qual personagem da lista do perfil; sem ele, o mais recente. */
  characterKey?: string
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const { t } = useTranslation()
  const armory = useWowArmory(userId, open, characterKey)
  const character = armory.data

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[90] bg-black/75" />
        <Dialog.Content
          aria-describedby={undefined}
          // No celular o modal ocupa a tela inteira; a partir de `sm` é uma janela centralizada.
          data-fixed-dark
          className="fixed z-[90] inset-0 h-dvh w-full overflow-hidden rounded-none bg-[#0E0F13] text-text-primary outline-none select-text sm:inset-auto sm:left-1/2 sm:top-1/2 sm:h-auto sm:max-h-[92dvh] sm:w-[min(96vw,56rem)] sm:-translate-x-1/2 sm:-translate-y-1/2 sm:overflow-y-auto sm:rounded-[18px] sm:shadow-[0_0_0_1px_#2B2D33,0_24px_60px_rgba(0,0,0,.6)]"
        >
          <Dialog.Title className="sr-only">
            {character ? `${character.name} ${character.surname}`.trim() : t('wow.armory.title')}
          </Dialog.Title>
          <Dialog.Close
            aria-label={t('common.close')}
            className="absolute right-3 top-[max(0.75rem,env(safe-area-inset-top))] z-10 flex size-8 items-center justify-center rounded-full bg-black/50 text-text-normal transition-colors hover:bg-black/70 hover:text-white"
          >
            <X size={16} aria-hidden />
          </Dialog.Close>

          {armory.isPending && <WowArmoryLoading className="h-full min-h-[22rem]" />}

          {armory.isError && (
            <div className="flex h-full min-h-[22rem] flex-col items-center justify-center gap-3 px-6 text-center" role="alert">
              <Swords size={28} className="text-text-muted" aria-hidden />
              <p className="max-w-sm text-sm font-bold text-text-normal">{errorText(armory.error, t)}</p>
              <button
                type="button"
                onClick={() => void armory.refetch()}
                className="inline-flex h-9 items-center gap-2 rounded-lg bg-bg-surface px-3.5 text-[13px] font-extrabold text-text-primary hover:bg-bg-active"
              >
                <RefreshCw size={14} aria-hidden /> {t('wow.armory.retry')}
              </button>
            </div>
          )}

          {character && <ArmoryBody character={character} />}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

function errorText(error: unknown, t: (key: string) => string): string {
  const status = (error as { status?: number } | null)?.status
  if (status === 404) return t('wow.armory.notFound')
  if (status === 429) return t('wow.armory.rateLimited')
  return t('wow.armory.unavailable')
}

/** Centro do personagem na imagem do render (1600x1200) quando não dá para medir: o de um modelo médio. */
const DEFAULT_CENTER = { x: 714, y: 700 }

/**
 * Onde o personagem realmente está na imagem do render. Cada raça/pose ocupa uma área diferente (braço
 * esticado, cajado, tauren grande), então um centro fixo deixa uns descentralizados. Mede a caixa dos
 * pixels visíveis; se a imagem não puder ser lida (CORS, sem canvas), usa o centro padrão.
 */
function useRenderCenter(src: string | null): { x: number; y: number } {
  const [measured, setMeasured] = useState<{ src: string; x: number; y: number } | null>(null)

  useEffect(() => {
    if (!src) return
    let cancelled = false
    const img = new Image()
    img.crossOrigin = 'anonymous'
    img.onload = () => {
      try {
        const scale = 4
        const w = Math.round(img.naturalWidth / scale)
        const h = Math.round(img.naturalHeight / scale)
        const ctx = Object.assign(document.createElement('canvas'), { width: w, height: h }).getContext('2d')
        if (!ctx || w === 0 || h === 0) return
        ctx.drawImage(img, 0, 0, w, h)
        const { data } = ctx.getImageData(0, 0, w, h)
        let minX = w
        let maxX = -1
        let minY = h
        let maxY = -1
        for (let y = 0; y < h; y++) {
          for (let x = 0; x < w; x++) {
            if (data[(y * w + x) * 4 + 3] > 60) {
              if (x < minX) minX = x
              if (x > maxX) maxX = x
              if (y < minY) minY = y
              if (y > maxY) maxY = y
            }
          }
        }
        if (maxX < minX || maxY < minY || cancelled) return
        // Em pixels da imagem original (a medida foi feita numa cópia reduzida).
        setMeasured({ src, x: ((minX + maxX + 1) / 2) * scale, y: ((minY + maxY + 1) / 2) * scale })
      } catch {
        // Imagem de outra origem sem CORS: fica o centro padrão.
      }
    }
    img.src = src
    return () => {
      cancelled = true
    }
  }, [src])

  return measured && measured.src === src ? measured : DEFAULT_CENTER
}

const TABS = ['character', 'talents', 'professions', 'pvp'] as const
type ArmoryTab = (typeof TABS)[number]

function ArmoryBody({ character }: { character: WowArmoryCharacter }) {
  const { t } = useTranslation()
  const [tab, setTab] = useState<ArmoryTab>('character')
  const slots = armorySlots(character.items)
  const classStyle = wowClassStyle(character.classEnum.replace(/_/g, ''))
  const classColor = classStyle?.color ?? 'var(--color-text-primary)'
  const fullName = `${character.name} ${character.surname}`.trim()
  const center = useRenderCenter(character.render.foreground)

  return (
    <Tooltip.Provider delayDuration={80} skipDelayDuration={0}>
      {/* Altura fixa: trocar de aba não muda o tamanho do modal; só a área da aba rola se não couber. */}
      <div
        className="relative isolate flex h-dvh flex-col sm:h-[min(92dvh,46rem)]"
        data-testid="wow-armory"
        style={
          character.render.background
            ? { backgroundImage: `url(${character.render.background})`, backgroundSize: 'cover', backgroundPosition: 'center' }
            : undefined
        }
      >
        <div aria-hidden className="absolute inset-0 -z-10 bg-gradient-to-b from-black/70 via-black/25 to-black/70" />

        <header className="flex shrink-0 items-center gap-3 px-5 pb-4 pt-[max(1.25rem,env(safe-area-inset-top))] pr-14">
          <WowFactionIcon faction={character.faction} size={44} />
          <div className="min-w-0">
            <h2 className="truncate text-[22px] font-black leading-tight" style={{ color: classColor }} data-testid="armory-name">
              {fullName}
            </h2>
            <p className="truncate text-[13px] font-bold text-text-primary" data-testid="armory-subtitle">
              {t('wow.armory.levelLine', { level: character.level, race: character.race, class: character.class })}
            </p>
            <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-[12px] font-bold text-text-secondary">
              {character.guild && <span data-testid="armory-guild">&lt;{character.guild}&gt;</span>}
              {character.ruleset && (
                <span
                  className="rounded-md px-1.5 py-px text-[10.5px] font-black uppercase tracking-wide"
                  style={{ background: `${WOW_GOLD}22`, color: WOW_GOLD }}
                  data-testid="armory-ruleset"
                >
                  {character.ruleset}
                </span>
              )}
              {character.averageItemLevel != null && (
                <span data-testid="armory-ilvl">{t('wow.armory.avgItemLevel', { n: character.averageItemLevel })}</span>
              )}
            </p>
          </div>
        </header>

        <div
          role="tablist"
          aria-label={t('wow.armory.title')}
          className="flex shrink-0 gap-1.5 overflow-x-auto px-4 pb-4 pt-1 [scrollbar-width:none] sm:px-5 [&::-webkit-scrollbar]:hidden"
        >
          {TABS.map((id) => (
            <button
              key={id}
              type="button"
              role="tab"
              id={`armory-tab-${id}`}
              aria-selected={tab === id}
              aria-controls="armory-tabpanel"
              onClick={() => setTab(id)}
              className={`shrink-0 rounded-lg px-3.5 py-1.5 text-[13px] font-extrabold outline-none transition-colors focus-visible:ring-2 focus-visible:ring-white/60 ${
                tab === id ? 'bg-white/90 text-[#0E0F13]' : 'bg-black/50 text-text-normal hover:bg-black/70'
              }`}
              data-testid={`armory-tab-${id}`}
            >
              {t(`wow.armory.tab.${id}`)}
            </button>
          ))}
        </div>

        <div
          role="tabpanel"
          id="armory-tabpanel"
          aria-labelledby={`armory-tab-${tab}`}
          className="min-h-0 flex-1 overflow-y-auto pb-[env(safe-area-inset-bottom)]"
        >
          {tab === 'talents' && <TalentsTab character={character} />}
          {tab === 'professions' && <ProfessionsTab character={character} />}
          {tab === 'pvp' && <PvpTab character={character} />}
          {tab === 'character' && (
            <>
        {/*
          O render do Armory é uma imagem 1600x1200 com o personagem pequeno no meio. `--k` é a escala em rem
          por pixel da imagem e `--stage` a altura da área; `center` é o centro do personagem na imagem
          (medido, ver `useRenderCenter`): ele fica centrado e ocupa quase toda a altura, atrás dos itens. No
          celular os itens são só os ícones, uma coluna de cada lado, como no Armory da Blizzard.
        */}
        <div className="relative grid h-[27rem] grid-cols-2 grid-rows-1 gap-x-3 px-3 pb-3 sm:h-[31.5rem] sm:px-5">
          <div
            className="pointer-events-none absolute inset-0 overflow-hidden [--k:0.04rem] [--stage:27rem] sm:[--k:0.0533rem] sm:[--stage:31.5rem]"
            data-testid="armory-render"
          >
            {character.render.foreground ? (
              <img
                src={character.render.foreground}
                alt={fullName}
                className="absolute max-w-none"
                style={{
                  width: 'calc(1600 * var(--k))',
                  height: 'calc(1200 * var(--k))',
                  left: `calc(50% - ${center.x} * var(--k))`,
                  top: `calc(var(--stage) / 2 - ${center.y} * var(--k))`,
                }}
                draggable={false}
              />
            ) : (
              <Swords size={64} className="absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 text-white/20" aria-hidden />
            )}
          </div>

          <div className="relative flex h-full flex-col justify-between justify-self-start sm:w-[17rem]">
            {ARMORY_LEFT.map((slot) => (
              <ItemSlot key={slot} slot={slot} item={slots.get(slot)} side="left" />
            ))}
          </div>

          <div className="relative flex h-full flex-col justify-between justify-self-end sm:w-[17rem]">
            {ARMORY_RIGHT.map((slot) => (
              <ItemSlot key={slot} slot={slot} item={slots.get(slot)} side="right" />
            ))}
          </div>
        </div>

        <div className="flex flex-wrap justify-center gap-3 px-4 pb-4">
          {ARMORY_BOTTOM.filter((slot) => slot !== 'RANGED' || slots.has(slot)).map((slot) => (
            <ItemSlot key={slot} slot={slot} item={slots.get(slot)} side="top" />
          ))}
        </div>
            </>
          )}
        </div>
      </div>
    </Tooltip.Provider>
  )
}

const SLOT_BOX = 'size-12 shrink-0 sm:size-14'

/** Um slot de equipamento: o ícone com a cor da raridade, o nome e o nível do item, e o tooltip. */
function ItemSlot({ slot, item, side }: { slot: string; item: ArmoryItem | undefined; side: 'left' | 'right' | 'top' }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)

  if (!item) {
    return (
      <div className={`flex items-center gap-2.5 ${side === 'right' ? 'flex-row-reverse' : ''}`} data-testid={`armory-slot-${slot}`}>
        {/* The slot's icon, from the sprite. */}
        <span
          className={`${SLOT_BOX} border border-[#333] bg-black bg-no-repeat opacity-90`}
          style={{
            backgroundImage: `url(${emptySlotsSprite})`,
            backgroundSize: '100% auto',
            backgroundPosition: `0 ${(armoryEmptyIconIndex(slot) / (ARMORY_EMPTY_ICON_COUNT - 1)) * 100}%`,
          }}
          role="img"
          aria-label={t('wow.armory.emptySlot', { slot: t(`wow.armory.slot.${slot}`) })}
        />
      </div>
    )
  }

  const color = armoryQualityColor(item.quality)
  const tooltipSide = side === 'top' ? 'top' : side === 'left' ? 'right' : 'left'

  return (
    <Tooltip.Root open={open} onOpenChange={setOpen}>
      <Tooltip.Trigger asChild>
        <button
          type="button"
          onClick={() => setOpen((v) => !v)}
          className={`flex min-w-0 max-w-full items-center gap-2.5 rounded-lg text-left outline-none focus-visible:ring-2 focus-visible:ring-white/60 ${
            side === 'right' ? 'flex-row-reverse self-end text-right' : 'self-start'
          }`}
          data-testid={`armory-slot-${slot}`}
        >
          <span
            className={`${SLOT_BOX} overflow-hidden rounded-lg bg-black/60`}
            style={{ boxShadow: `inset 0 0 0 2px ${color}, 0 0 10px ${color}55` }}
          >
            {item.icon && <img src={item.icon} alt="" className="size-full object-cover" loading="lazy" draggable={false} />}
          </span>
          {side !== 'top' && (
            <span className="hidden min-w-0 flex-1 sm:block">
              <span className="block truncate text-[12.5px] font-extrabold leading-tight" style={{ color }}>
                {item.name}
              </span>
              {item.itemLevel != null && (
                <span className="block text-[11px] font-bold leading-tight text-text-secondary">{item.itemLevel}</span>
              )}
            </span>
          )}
        </button>
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content
          side={tooltipSide}
          align={side === 'top' ? 'center' : 'start'}
          sideOffset={10}
          collisionPadding={8}
          className="z-[100] max-w-[min(20rem,92vw)] rounded-md border border-[#4a4a5c] bg-[#0b0b14]/95 px-3 py-2 text-[12.5px] leading-snug text-white shadow-xl"
        >
          <ItemTooltip item={item} color={color} />
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  )
}

/** O tooltip do item, na ordem do jogo. Os textos já vêm no idioma da interface. */
function ItemTooltip({ item, color }: { item: ArmoryItem; color: string }) {
  const { t } = useTranslation()
  const price = item.sellPrice
  const hasPrice = price && [price.gold, price.silver, price.copper].some((v) => v && v !== '0')

  return (
    <div className="flex flex-col gap-0.5" data-testid="armory-tooltip">
      <p className="text-[14px] font-black" style={{ color }}>
        {item.name}
      </p>
      {item.itemLevelText && <p style={{ color: '#FFD100' }}>{item.itemLevelText}</p>}
      {item.binding && <p>{item.binding}</p>}
      {(item.type || item.subclass) && (
        <p className="flex justify-between gap-6">
          <span>{item.type}</span>
          <span>{item.subclass}</span>
        </p>
      )}
      {item.weapon && (
        <>
          <p className="flex justify-between gap-6">
            <span>{item.weapon.damage}</span>
            <span>{item.weapon.speed}</span>
          </p>
          {item.weapon.dps && <p>{item.weapon.dps}</p>}
        </>
      )}
      {item.armor != null && item.armor > 0 && <p>{t('wow.armory.armor', { n: item.armor })}</p>}
      {item.stats.map((s, i) => (
        <p key={i} style={{ color: `rgb(${s.color.join(',')})` }}>
          {s.text}
        </p>
      ))}
      {item.enchantments.map((text, i) => (
        <p key={`e${i}`} className="text-[#1EFF00]">
          {text}
        </p>
      ))}
      {item.spells.map((text, i) => (
        <p key={`s${i}`} className="text-[#1EFF00]">
          {text}
        </p>
      ))}
      {item.durability && <p>{item.durability}</p>}
      {item.requirement && <p>{item.requirement}</p>}
      {hasPrice && price && (
        <p className="mt-0.5 flex flex-wrap items-center gap-1.5">
          <span>{price.header}</span>
          {price.gold !== '0' && price.gold && <span style={{ color: '#FFD100' }}>{price.gold}g</span>}
          {price.silver !== '0' && price.silver && <span style={{ color: '#C0C0C0' }}>{price.silver}s</span>}
          {price.copper !== '0' && price.copper && <span style={{ color: '#CD7F32' }}>{price.copper}c</span>}
        </p>
      )}
    </div>
  )
}
