// Generated from design/themes/*.json by scripts/gen-theme-css.mjs. Do not edit.

export type ThemeBase = 'dark' | 'light'

export interface ThemeInfo {
  id: string
  base: ThemeBase
  /** Corner radius in px (the default is 8). */
  radius: number
  /** How it is drawn besides its colors: `pixel` (bevels, stars, a landscape), `fantasy` (gold frames, metal keys, painted backgrounds) `frost` (ice, iron and stone) or `parchment` (aged paper, leather and gold). */
  style: 'default' | 'pixel' | 'fantasy' | 'frost' | 'parchment'
  /** The picker's little window: rail, background, text, faded text, accent. */
  swatch: { rail: string; bg: string; fg: string; muted: string; accent: string }
  /** Every token: where a theme of your own can start from. */
  colors: Record<string, string>
}

export const THEME_LIST: ThemeInfo[] = [
  {
    id: 'dark',
    base: 'dark',
    radius: 8,
    style: 'default',
    swatch: { rail: '#0E0F11', bg: '#1B1C20', fg: '#DBDEE1', muted: '#858B98', accent: '#7667F5' },
    colors: { 'bg-rail': '#0E0F11', 'bg-column': '#141518', 'bg-field': '#1E1F23', 'line': '#23252A', 'bg-primary': '#1B1C20', 'bg-sidebar': '#202127', 'bg-secondary': '#202127', 'bg-tertiary': '#1B1C20', 'bg-surface': '#2B2D33', 'bg-elevated': '#34363E', 'bg-hover': '#3B3E47', 'bg-active': '#34363E', 'bg-card': '#202127', 'text-primary': '#F2F3F5', 'text-normal': '#DBDEE1', 'text-secondary': '#B5BAC3', 'text-muted': '#858B98', 'text-link': '#28A9F5', 'text-brand': '#B9B1FF', 'text-danger': '#FF6B6E', 'text-success': '#35C98A', 'text-warning': '#F4B942', 'brand': '#7667F5', 'brand-hover': '#6554E6', 'accent': '#7667F5', 'accent-hover': '#6554E6', 'accent-text': '#FFFFFF', 'accent-link': '#28A9F5', 'online': '#35C98A', 'idle': '#F4B942', 'dnd': '#F04747', 'offline': '#858B98', 'danger': '#F04747', 'danger-hover': '#D93838', 'warning': '#F4B942', 'success': '#35C98A', 'success-hover': '#2EB37A', 'border': '#3C3F48', 'border-subtle': '#2B2D33' },
  },
  {
    id: 'amoled',
    base: 'dark',
    radius: 8,
    style: 'default',
    swatch: { rail: '#000000', bg: '#000000', fg: '#DBDEE1', muted: '#858B98', accent: '#7667F5' },
    colors: { 'bg-rail': '#000000', 'bg-column': '#0A0A0C', 'bg-field': '#0A0A0C', 'line': '#16171A', 'bg-primary': '#000000', 'bg-sidebar': '#0A0A0C', 'bg-secondary': '#0A0A0C', 'bg-tertiary': '#000000', 'bg-surface': '#16171A', 'bg-elevated': '#202127', 'bg-hover': '#2B2D33', 'bg-active': '#202127', 'bg-card': '#0A0A0C', 'text-primary': '#F2F3F5', 'text-normal': '#DBDEE1', 'text-secondary': '#B5BAC3', 'text-muted': '#858B98', 'text-link': '#28A9F5', 'text-brand': '#B9B1FF', 'text-danger': '#FF6B6E', 'text-success': '#35C98A', 'text-warning': '#F4B942', 'brand': '#7667F5', 'brand-hover': '#6554E6', 'accent': '#7667F5', 'accent-hover': '#6554E6', 'accent-text': '#FFFFFF', 'accent-link': '#28A9F5', 'online': '#35C98A', 'idle': '#F4B942', 'dnd': '#F04747', 'offline': '#858B98', 'danger': '#F04747', 'danger-hover': '#D93838', 'warning': '#F4B942', 'success': '#35C98A', 'success-hover': '#2EB37A', 'border': '#2B2D33', 'border-subtle': '#16171A' },
  },
  {
    id: 'ocean',
    base: 'dark',
    radius: 8,
    style: 'default',
    swatch: { rail: '#020D18', bg: '#0A1723', fg: '#D6DFE8', muted: '#8E9AA5', accent: '#007E9C' },
    colors: { 'bg-rail': '#020D18', 'bg-column': '#06131E', 'bg-field': '#0D1B26', 'line': '#15232F', 'bg-primary': '#0A1723', 'bg-sidebar': '#0E1C28', 'bg-secondary': '#0E1C28', 'bg-tertiary': '#0A1723', 'bg-surface': '#1B2936', 'bg-elevated': '#23323F', 'bg-hover': '#2A3845', 'bg-active': '#23323F', 'bg-card': '#0E1C28', 'text-primary': '#EFF6FD', 'text-normal': '#D6DFE8', 'text-secondary': '#B1BCC6', 'text-muted': '#8E9AA5', 'text-link': '#55C2FF', 'text-brand': '#7AD3E9', 'text-danger': '#FF877F', 'text-success': '#63D18F', 'text-warning': '#EFA831', 'brand': '#007E9C', 'brand-hover': '#006C89', 'accent': '#007E9C', 'accent-hover': '#006C89', 'accent-text': '#FFFFFF', 'accent-link': '#55C2FF', 'online': '#1BA461', 'idle': '#F5AE39', 'dnd': '#F65B58', 'offline': '#8E9AA5', 'danger': '#F65B58', 'danger-hover': '#BE222A', 'warning': '#F5AE39', 'success': '#1BA461', 'success-hover': '#00884B', 'border': '#303F4C', 'border-subtle': '#1B2936' },
  },
  {
    id: 'forest',
    base: 'dark',
    radius: 8,
    style: 'default',
    swatch: { rail: '#040F09', bg: '#0D1913', fg: '#D8E0DB', muted: '#919B95', accent: '#008557' },
    colors: { 'bg-rail': '#040F09', 'bg-column': '#09150E', 'bg-field': '#101D16', 'line': '#18251E', 'bg-primary': '#0D1913', 'bg-sidebar': '#111E17', 'bg-secondary': '#111E17', 'bg-tertiary': '#0D1913', 'bg-surface': '#1E2B24', 'bg-elevated': '#27342C', 'bg-hover': '#2D3A33', 'bg-active': '#27342C', 'bg-card': '#111E17', 'text-primary': '#F0F7F3', 'text-normal': '#D8E0DB', 'text-secondary': '#B4BDB8', 'text-muted': '#919B95', 'text-link': '#55C2FF', 'text-brand': '#8DD7B2', 'text-danger': '#FF877F', 'text-success': '#63D18F', 'text-warning': '#EFA831', 'brand': '#008557', 'brand-hover': '#007346', 'accent': '#008557', 'accent-hover': '#007346', 'accent-text': '#FFFFFF', 'accent-link': '#55C2FF', 'online': '#1BA461', 'idle': '#F5AE39', 'dnd': '#F65B58', 'offline': '#919B95', 'danger': '#F65B58', 'danger-hover': '#BE222A', 'warning': '#F5AE39', 'success': '#1BA461', 'success-hover': '#00884B', 'border': '#334139', 'border-subtle': '#1E2B24' },
  },
  {
    id: 'plum',
    base: 'dark',
    radius: 8,
    style: 'default',
    swatch: { rail: '#130813', bg: '#1D111E', fg: '#E3DBE4', muted: '#9F94A0', accent: '#C44681' },
    colors: { 'bg-rail': '#130813', 'bg-column': '#180D19', 'bg-field': '#211521', 'line': '#291D2A', 'bg-primary': '#1D111E', 'bg-sidebar': '#221622', 'bg-secondary': '#221622', 'bg-tertiary': '#1D111E', 'bg-surface': '#2F2330', 'bg-elevated': '#382B39', 'bg-hover': '#3F313F', 'bg-active': '#382B39', 'bg-card': '#221622', 'text-primary': '#F9F2FA', 'text-normal': '#E3DBE4', 'text-secondary': '#C1B7C1', 'text-muted': '#9F94A0', 'text-link': '#55C2FF', 'text-brand': '#FFA3C8', 'text-danger': '#FF877F', 'text-success': '#63D18F', 'text-warning': '#EFA831', 'brand': '#C44681', 'brand-hover': '#B0336F', 'accent': '#C44681', 'accent-hover': '#B0336F', 'accent-text': '#FFFFFF', 'accent-link': '#55C2FF', 'online': '#1BA461', 'idle': '#F5AE39', 'dnd': '#F65B58', 'offline': '#9F94A0', 'danger': '#F65B58', 'danger-hover': '#BE222A', 'warning': '#F5AE39', 'success': '#1BA461', 'success-hover': '#00884B', 'border': '#453846', 'border-subtle': '#2F2330' },
  },
  {
    id: 'ember',
    base: 'dark',
    radius: 8,
    style: 'default',
    swatch: { rail: '#120A06', bg: '#1D140F', fg: '#E3DCD9', muted: '#9F9691', accent: '#C3501A' },
    colors: { 'bg-rail': '#120A06', 'bg-column': '#180F0A', 'bg-field': '#201712', 'line': '#291F1A', 'bg-primary': '#1D140F', 'bg-sidebar': '#221813', 'bg-secondary': '#221813', 'bg-tertiary': '#1D140F', 'bg-surface': '#2F2520', 'bg-elevated': '#382E28', 'bg-hover': '#3F342E', 'bg-active': '#382E28', 'bg-card': '#221813', 'text-primary': '#F9F4F1', 'text-normal': '#E3DCD9', 'text-secondary': '#C1B9B4', 'text-muted': '#9F9691', 'text-link': '#55C2FF', 'text-brand': '#FFAC8A', 'text-danger': '#FF877F', 'text-success': '#63D18F', 'text-warning': '#EFA831', 'brand': '#C3501A', 'brand-hover': '#AE3D00', 'accent': '#C3501A', 'accent-hover': '#AE3D00', 'accent-text': '#FFFFFF', 'accent-link': '#55C2FF', 'online': '#1BA461', 'idle': '#F5AE39', 'dnd': '#F65B58', 'offline': '#9F9691', 'danger': '#F65B58', 'danger-hover': '#BE222A', 'warning': '#F5AE39', 'success': '#1BA461', 'success-hover': '#00884B', 'border': '#453B35', 'border-subtle': '#2F2520' },
  },
  {
    id: 'pixel',
    base: 'dark',
    radius: 6,
    style: 'pixel',
    swatch: { rail: '#0D0C21', bg: '#110F28', fg: '#E2DEF0', muted: '#9488C8', accent: '#673DEE' },
    colors: { 'bg-rail': '#0D0C21', 'bg-column': '#100F27', 'bg-field': '#1E163D', 'line': '#2A1F55', 'bg-primary': '#110F28', 'bg-sidebar': '#100F27', 'bg-secondary': '#15123A', 'bg-tertiary': '#110F28', 'bg-surface': '#2C1E55', 'bg-elevated': '#362566', 'bg-hover': '#2A1F5A', 'bg-active': '#312182', 'bg-card': '#17133A', 'text-primary': '#F0EDFA', 'text-normal': '#E2DEF0', 'text-secondary': '#B9AEE2', 'text-muted': '#9488C8', 'text-link': '#7FB8FF', 'text-brand': '#C3B2FF', 'text-danger': '#FF7A8A', 'text-success': '#70E590', 'text-warning': '#FFCF5C', 'brand': '#673DEE', 'brand-hover': '#5A30DB', 'accent': '#673DEE', 'accent-hover': '#5A30DB', 'accent-text': '#FFFFFF', 'accent-link': '#7FB8FF', 'online': '#70E590', 'idle': '#FFCF5C', 'dnd': '#F0476A', 'offline': '#6D6496', 'danger': '#D83A55', 'danger-hover': '#BF2E47', 'warning': '#FFCF5C', 'success': '#2F9E5A', 'success-hover': '#278A4D', 'border': '#4A3487', 'border-subtle': '#2F2259' },
  },
  {
    id: 'fortress',
    base: 'dark',
    radius: 4,
    style: 'fantasy',
    swatch: { rail: '#0E0A07', bg: '#120D0A', fg: '#EADFC8', muted: '#A8916F', accent: '#9E160D' },
    colors: { 'bg-rail': '#0E0A07', 'bg-column': '#140F0B', 'bg-field': '#1B140F', 'line': '#3A2914', 'bg-primary': '#120D0A', 'bg-sidebar': '#140F0B', 'bg-secondary': '#19120D', 'bg-tertiary': '#120D0A', 'bg-surface': '#261B12', 'bg-elevated': '#2F2217', 'bg-hover': '#36271A', 'bg-active': '#4A2F14', 'bg-card': '#19120D', 'text-primary': '#F8EEDB', 'text-normal': '#EADFC8', 'text-secondary': '#CFBE9C', 'text-muted': '#A8916F', 'text-link': '#4FB0FF', 'text-brand': '#FFD100', 'text-danger': '#FF6B5B', 'text-success': '#4BE34B', 'text-warning': '#FFD100', 'brand': '#9E160D', 'brand-hover': '#7E1009', 'accent': '#9E160D', 'accent-hover': '#7E1009', 'accent-text': '#FFD100', 'accent-link': '#4FB0FF', 'online': '#1EC31E', 'idle': '#FFB400', 'dnd': '#E0312B', 'offline': '#8A7458', 'danger': '#C42A20', 'danger-hover': '#A3211A', 'warning': '#E0A100', 'success': '#1E9A35', 'success-hover': '#17802C', 'border': '#A07B2C', 'border-subtle': '#4A3520' },
  },
  {
    id: 'frost',
    base: 'dark',
    radius: 4,
    style: 'frost',
    swatch: { rail: '#0A1219', bg: '#13202A', fg: '#DCE8F1', muted: '#8DA4B5', accent: '#1F6FB2' },
    colors: { 'bg-rail': '#0A1219', 'bg-column': '#0F1A23', 'bg-field': '#0B141B', 'line': '#22323F', 'bg-primary': '#13202A', 'bg-sidebar': '#0F1A23', 'bg-secondary': '#15232E', 'bg-tertiary': '#13202A', 'bg-surface': '#1C2C39', 'bg-elevated': '#223545', 'bg-hover': '#26394A', 'bg-active': '#2C4458', 'bg-card': '#15232E', 'text-primary': '#F1F7FC', 'text-normal': '#DCE8F1', 'text-secondary': '#B3C7D6', 'text-muted': '#8DA4B5', 'text-link': '#7FCBFF', 'text-brand': '#8FD8FF', 'text-danger': '#FF8A80', 'text-success': '#6FE09A', 'text-warning': '#F2C46B', 'brand': '#1F6FB2', 'brand-hover': '#195D96', 'accent': '#1F6FB2', 'accent-hover': '#195D96', 'accent-text': '#FFFFFF', 'accent-link': '#7FCBFF', 'online': '#3FCB6E', 'idle': '#F2B33D', 'dnd': '#EE4B4B', 'offline': '#6E8596', 'danger': '#D93A3A', 'danger-hover': '#B92F2F', 'warning': '#E0A43A', 'success': '#25995A', 'success-hover': '#1E804B', 'border': '#6E8EA6', 'border-subtle': '#24384A' },
  },
  {
    id: 'light',
    base: 'light',
    radius: 8,
    style: 'default',
    swatch: { rail: '#E3E5E8', bg: '#F2F3F5', fg: '#2E3338', muted: '#656D78', accent: '#7667F5' },
    colors: { 'bg-rail': '#E3E5E8', 'bg-column': '#F2F3F5', 'bg-field': '#FFFFFF', 'line': '#D4D7DC', 'bg-primary': '#F2F3F5', 'bg-sidebar': '#E3E5E8', 'bg-secondary': '#E3E5E8', 'bg-tertiary': '#FFFFFF', 'bg-surface': '#EBEDEF', 'bg-elevated': '#FFFFFF', 'bg-hover': '#D9DCE0', 'bg-active': '#CBCFD5', 'bg-card': '#202127', 'text-primary': '#1F2328', 'text-normal': '#2E3338', 'text-secondary': '#4F5660', 'text-muted': '#656D78', 'text-link': '#1372AD', 'text-brand': '#5B4BD6', 'text-danger': '#C62F33', 'text-success': '#157D54', 'text-warning': '#95640D', 'brand': '#7667F5', 'brand-hover': '#6554E6', 'accent': '#7667F5', 'accent-hover': '#6554E6', 'accent-text': '#FFFFFF', 'accent-link': '#28A9F5', 'online': '#35C98A', 'idle': '#F4B942', 'dnd': '#F04747', 'offline': '#858B98', 'danger': '#F04747', 'danger-hover': '#D93838', 'warning': '#F4B942', 'success': '#35C98A', 'success-hover': '#2EB37A', 'border': '#D4D7DC', 'border-subtle': '#E3E5E8' },
  },
  {
    id: 'sand',
    base: 'light',
    radius: 8,
    style: 'default',
    swatch: { rail: '#E5DDD0', bg: '#FEF6E8', fg: '#302D28', muted: '#67635A', accent: '#00818E' },
    colors: { 'bg-rail': '#E5DDD0', 'bg-column': '#F7EFE2', 'bg-field': '#FFFCEF', 'line': '#E3DBCE', 'bg-primary': '#FEF6E8', 'bg-sidebar': '#F7EFE2', 'bg-secondary': '#F7EFE2', 'bg-tertiary': '#FEF6E8', 'bg-surface': '#EFE7D9', 'bg-elevated': '#E7DED1', 'bg-hover': '#E0D8CB', 'bg-active': '#E7DED1', 'bg-card': '#F7EFE2', 'text-primary': '#1D1A16', 'text-normal': '#302D28', 'text-secondary': '#514C46', 'text-muted': '#67635A', 'text-link': '#006AAA', 'text-brand': '#00616A', 'text-danger': '#B02A2D', 'text-success': '#00793D', 'text-warning': '#935200', 'brand': '#00818E', 'brand-hover': '#00707C', 'accent': '#00818E', 'accent-hover': '#00707C', 'accent-text': '#FFFFFF', 'accent-link': '#006AAA', 'online': '#1BA461', 'idle': '#DE9300', 'dnd': '#F65B58', 'offline': '#67635A', 'danger': '#F65B58', 'danger-hover': '#BE222A', 'warning': '#DE9300', 'success': '#1BA461', 'success-hover': '#00884B', 'border': '#D8D0C3', 'border-subtle': '#EFE7D9' },
  },
  {
    id: 'parchment',
    base: 'light',
    radius: 4,
    style: 'parchment',
    swatch: { rail: '#1C130B', bg: '#E6CD9C', fg: '#2B1C0E', muted: '#5C4124', accent: '#9E160D' },
    colors: { 'bg-rail': '#1C130B', 'bg-column': '#D8BB86', 'bg-field': '#F3E5C4', 'line': '#A9884F', 'bg-primary': '#E6CD9C', 'bg-sidebar': '#D8BB86', 'bg-secondary': '#DEC390', 'bg-tertiary': '#E6CD9C', 'bg-surface': '#D3B57D', 'bg-elevated': '#F0DFB9', 'bg-hover': '#CCAD73', 'bg-active': '#C4A262', 'bg-card': '#EAD5AA', 'text-primary': '#1C1108', 'text-normal': '#2B1C0E', 'text-secondary': '#45301A', 'text-muted': '#5C4124', 'text-link': '#1B4A96', 'text-brand': '#7A190E', 'text-danger': '#9C1A10', 'text-success': '#1D5E1F', 'text-warning': '#7A4F00', 'brand': '#9E160D', 'brand-hover': '#7E1009', 'accent': '#9E160D', 'accent-hover': '#7E1009', 'accent-text': '#FFD100', 'accent-link': '#1B4A96', 'online': '#2E8B3A', 'idle': '#C98A12', 'dnd': '#C0281E', 'offline': '#7D6646', 'danger': '#B3241A', 'danger-hover': '#921C13', 'warning': '#B7791F', 'success': '#2E7D32', 'success-hover': '#256628', 'border': '#8C6A2E', 'border-subtle': '#BE9D62' },
  },
  {
    id: 'lavender',
    base: 'light',
    radius: 8,
    style: 'default',
    swatch: { rail: '#DDDCEE', bg: '#F6F4FF', fg: '#2E2D34', muted: '#63626D', accent: '#7262DD' },
    colors: { 'bg-rail': '#DDDCEE', 'bg-column': '#EFEEFF', 'bg-field': '#FDFBFF', 'line': '#DCDAEC', 'bg-primary': '#F6F4FF', 'bg-sidebar': '#EFEEFF', 'bg-secondary': '#EFEEFF', 'bg-tertiary': '#F6F4FF', 'bg-surface': '#E7E5F8', 'bg-elevated': '#DFDDF0', 'bg-hover': '#D8D7E9', 'bg-active': '#DFDDF0', 'bg-card': '#EFEEFF', 'text-primary': '#1A1A1F', 'text-normal': '#2E2D34', 'text-secondary': '#4D4C55', 'text-muted': '#63626D', 'text-link': '#006AAA', 'text-brand': '#504797', 'text-danger': '#B02A2D', 'text-success': '#00793D', 'text-warning': '#935200', 'brand': '#7262DD', 'brand-hover': '#624FC8', 'accent': '#7262DD', 'accent-hover': '#624FC8', 'accent-text': '#FFFFFF', 'accent-link': '#006AAA', 'online': '#1BA461', 'idle': '#DE9300', 'dnd': '#F65B58', 'offline': '#63626D', 'danger': '#F65B58', 'danger-hover': '#BE222A', 'warning': '#DE9300', 'success': '#1BA461', 'success-hover': '#00884B', 'border': '#D0CFE1', 'border-subtle': '#E7E5F8' },
  },
  {
    id: 'high-contrast',
    base: 'dark',
    radius: 8,
    style: 'default',
    swatch: { rail: '#000000', bg: '#000000', fg: '#FFFFFF', muted: '#C2C2C2', accent: '#9D92FF' },
    colors: { 'bg-rail': '#000000', 'bg-column': '#0A0A0C', 'bg-field': '#0A0A0C', 'line': '#16171A', 'bg-primary': '#000000', 'bg-sidebar': '#0A0A0C', 'bg-secondary': '#0A0A0C', 'bg-tertiary': '#000000', 'bg-surface': '#16171A', 'bg-elevated': '#202127', 'bg-hover': '#2B2D33', 'bg-active': '#202127', 'bg-card': '#0A0A0C', 'text-primary': '#FFFFFF', 'text-normal': '#FFFFFF', 'text-secondary': '#E6E6E6', 'text-muted': '#C2C2C2', 'text-link': '#5CC8FF', 'text-brand': '#B3AAFF', 'text-danger': '#FF6B6B', 'text-success': '#4BE3A4', 'text-warning': '#FFD166', 'brand': '#9D92FF', 'brand-hover': '#6554E6', 'accent': '#9D92FF', 'accent-hover': '#B3AAFF', 'accent-text': '#000000', 'accent-link': '#28A9F5', 'online': '#35C98A', 'idle': '#F4B942', 'dnd': '#F04747', 'offline': '#858B98', 'danger': '#FF6B6B', 'danger-hover': '#D93838', 'warning': '#FFD166', 'success': '#4BE3A4', 'success-hover': '#2EB37A', 'border': '#FFFFFF', 'border-subtle': '#8A8A8A' },
  },
]
