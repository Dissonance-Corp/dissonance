import { useTranslation } from 'react-i18next'
import { WOW_GOLD } from '@/components/wow/WowIcons'
import type { ArmoryProfession, ArmorySpec, WowArmoryCharacter } from '@/lib/wowArmory'

// -- Talentos ------------------------------------------------------------------------------------

/** The talents the character has, by specialization, as Blizzard's Armory tells them. */
export function TalentsTab({ character }: { character: WowArmoryCharacter }) {
  const { t } = useTranslation()
  const specs = character.specs.filter((spec) => spec.talents.length > 0)

  if (specs.length === 0) {
    return (
      <p className="px-5 py-10 text-center text-sm font-bold text-text-secondary" data-testid="armory-talents">
        {t('wow.armory.talents.none')}
      </p>
    )
  }

  return (
    <div className="grid items-start gap-3 px-4 pb-4 sm:grid-cols-[repeat(auto-fit,minmax(14rem,1fr))] sm:px-5" data-testid="armory-talents">
      {specs.map((spec) => (
        <SpecTalents key={spec.id} spec={spec} />
      ))}
    </div>
  )
}

function SpecTalents({ spec }: { spec: ArmorySpec }) {
  const { t } = useTranslation()

  return (
    <section className="overflow-hidden rounded-xl border border-white/10 bg-black/60" data-testid={`armory-spec-${spec.id}`}>
      <header className="flex items-center gap-2.5 bg-black/70 px-3 py-2">
        {spec.icon && <img src={spec.icon} alt="" className="size-9 shrink-0 rounded-md border border-white/20" draggable={false} />}
        <div className="min-w-0">
          <h3 className="truncate text-[13.5px] font-black text-text-primary">{spec.name}</h3>
          <p className="text-[11.5px] font-bold text-text-secondary">{t('wow.armory.talents.points', { n: spec.spentPoints })}</p>
        </div>
      </header>
      <ul>
        {spec.talents.map((talent) => (
          <li key={talent.id} className="flex gap-2.5 border-t border-white/10 px-3 py-2" data-testid={`armory-talent-${talent.id}`}>
            {talent.icon && (
              <img src={talent.icon} alt="" loading="lazy" className="size-9 shrink-0 rounded-md border border-white/20" draggable={false} />
            )}
            <div className="min-w-0 flex-1">
              <div className="flex items-baseline justify-between gap-2">
                <h4 className="min-w-0 text-[13px] font-black leading-tight text-text-primary">{talent.name}</h4>
                <span className="shrink-0 text-[11.5px] font-extrabold" style={{ color: WOW_GOLD }}>
                  {t('wow.armory.talents.rank', { rank: talent.rank })}
                </span>
              </div>
              {talent.description && <p className="mt-0.5 text-[11.5px] leading-snug text-text-secondary">{talent.description}</p>}
            </div>
          </li>
        ))}
      </ul>
    </section>
  )
}

// -- Profissões ----------------------------------------------------------------------------------

export function ProfessionsTab({ character }: { character: WowArmoryCharacter }) {
  const { t } = useTranslation()
  const { primaries, secondaries } = character.professions

  if (primaries.length === 0 && secondaries.length === 0) {
    return (
      <p className="px-5 py-10 text-center text-sm font-bold text-text-secondary" data-testid="armory-professions">
        {t('wow.armory.professions.none')}
      </p>
    )
  }

  return (
    <div className="grid gap-4 px-4 pb-4 sm:grid-cols-2 sm:px-5" data-testid="armory-professions">
      <ProfessionGroup title={t('wow.armory.professions.primary')} list={primaries} />
      <ProfessionGroup title={t('wow.armory.professions.secondary')} list={secondaries} />
    </div>
  )
}

function ProfessionGroup({ title, list }: { title: string; list: ArmoryProfession[] }) {
  if (list.length === 0) return null
  return (
    <section>
      <h3 className="mb-2 text-[12px] font-black uppercase tracking-wide text-text-secondary">{title}</h3>
      <ul className="flex flex-col gap-2">
        {list.map((p, i) => (
          <li key={p.id ?? i} className="flex gap-3 rounded-xl border border-white/10 bg-black/60 p-3" data-testid="armory-profession">
            {p.icon && <img src={p.icon} alt="" className="size-11 shrink-0 rounded-lg border border-white/20" draggable={false} />}
            <div className="min-w-0 flex-1">
              <div className="flex items-baseline justify-between gap-2">
                <h4 className="truncate text-[14px] font-black text-text-primary">{p.name}</h4>
                <span className="shrink-0 text-[12.5px] font-extrabold" style={{ color: WOW_GOLD }}>
                  {p.skill}/{p.max}
                </span>
              </div>
              <div
                className="my-1.5 h-2 overflow-hidden rounded-full bg-white/10"
                role="progressbar"
                aria-label={p.name}
                aria-valuemin={0}
                aria-valuemax={p.max}
                aria-valuenow={p.skill}
              >
                <div
                  className="h-full rounded-full"
                  style={{ width: `${p.max > 0 ? Math.min(100, (p.skill / p.max) * 100) : 0}%`, background: WOW_GOLD }}
                />
              </div>
              {p.description && <p className="line-clamp-2 text-[11.5px] leading-snug text-text-secondary">{p.description}</p>}
            </div>
          </li>
        ))}
      </ul>
    </section>
  )
}

// -- Jogador x Jogador ---------------------------------------------------------------------------

export function PvpTab({ character }: { character: WowArmoryCharacter }) {
  const { t } = useTranslation()
  const pvp = character.pvp ?? { honorableKills: 0, rank: 0, ratings: [] }

  return (
    <div className="flex flex-col gap-3 px-4 pb-4 sm:px-5" data-testid="armory-pvp">
      <div className="grid grid-cols-2 gap-3">
        <Stat label={t('wow.armory.pvp.honorableKills')} value={pvp.honorableKills} testId="armory-pvp-hk" />
        <Stat label={t('wow.armory.pvp.rank')} value={pvp.rank} testId="armory-pvp-rank" />
      </div>
      {pvp.ratings.length > 0 && (
        <div className="overflow-x-auto rounded-xl border border-white/10 bg-black/60">
          <table className="w-full min-w-[20rem] text-left text-[13px]">
            <thead className="text-[11.5px] uppercase tracking-wide text-text-secondary">
              <tr>
                <th className="px-3 py-2" />
                <th className="px-3 py-2 text-right">{t('wow.armory.pvp.rating')}</th>
                <th className="px-3 py-2 text-right">{t('wow.armory.pvp.wins')}</th>
                <th className="px-3 py-2 text-right">{t('wow.armory.pvp.losses')}</th>
              </tr>
            </thead>
            <tbody>
              {pvp.ratings.map((r) => (
                <tr key={r.bracket} className="border-t border-white/10" data-testid={`armory-pvp-${r.bracket}`}>
                  <th scope="row" className="px-3 py-2 font-extrabold text-text-primary">
                    {t(`wow.armory.pvp.bracket.${r.bracket}`)}
                  </th>
                  <td className="px-3 py-2 text-right font-extrabold" style={{ color: WOW_GOLD }}>
                    {r.rating}
                  </td>
                  <td className="px-3 py-2 text-right text-[#1EFF00]">{r.wins}</td>
                  <td className="px-3 py-2 text-right text-[#FF6B6B]">{r.losses}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  )
}

function Stat({ label, value, testId }: { label: string; value: number; testId: string }) {
  return (
    <div className="rounded-xl border border-white/10 bg-black/60 px-4 py-3">
      <p className="text-[11.5px] font-black uppercase tracking-wide text-text-secondary">{label}</p>
      <p className="text-[22px] font-black text-text-primary" data-testid={testId}>
        {value}
      </p>
    </div>
  )
}
