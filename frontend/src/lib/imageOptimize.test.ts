import { describe, expect, it } from 'vitest'
import { fitWithin, isOptimizable, optimizeImage, webpName, worthKeeping } from './imageOptimize'

describe('fitWithin', () => {
  it('não mexe em imagem que já cabe', () => {
    expect(fitWithin(1920, 1080)).toEqual({ width: 1920, height: 1080 })
  })

  it('reduz o maior lado mantendo a proporção', () => {
    expect(fitWithin(4000, 3000)).toEqual({ width: 2048, height: 1536 })
    expect(fitWithin(3000, 6000)).toEqual({ width: 1024, height: 2048 })
  })

  it('nunca devolve lado zero', () => {
    expect(fitWithin(100000, 10).height).toBe(1)
  })
})

describe('worthKeeping', () => {
  it('aceita qualquer ganho quando a imagem foi reduzida', () => {
    expect(worthKeeping(1000, 999, true)).toBe(true)
    expect(worthKeeping(1000, 1000, true)).toBe(false)
  })

  it('sem redução, exige ao menos 10% de economia', () => {
    expect(worthKeeping(1000, 900, false)).toBe(true)
    expect(worthKeeping(1000, 950, false)).toBe(false)
  })

  it('rejeita resultado vazio', () => {
    expect(worthKeeping(1000, 0, true)).toBe(false)
  })
})

describe('isOptimizable / webpName', () => {
  it('só JPEG, PNG e WebP', () => {
    expect(isOptimizable('image/jpeg')).toBe(true)
    expect(isOptimizable('image/png')).toBe(true)
    expect(isOptimizable('image/webp')).toBe(true)
    expect(isOptimizable('image/gif')).toBe(false)
    expect(isOptimizable('image/svg+xml')).toBe(false)
    expect(isOptimizable('video/mp4')).toBe(false)
  })

  it('troca a extensão por .webp', () => {
    expect(webpName('foto.final.JPG')).toBe('foto.final.webp')
    expect(webpName('semextensao')).toBe('semextensao.webp')
  })
})

describe('optimizeImage', () => {
  it('devolve o mesmo arquivo quando não é uma imagem otimizável', async () => {
    const gif = new File(['x'], 'a.gif', { type: 'image/gif' })
    expect(await optimizeImage(gif)).toBe(gif)
  })

  it('devolve o original quando o ambiente não consegue decodificar', async () => {
    const png = new File(['not really a png'], 'a.png', { type: 'image/png' })
    expect(await optimizeImage(png)).toBe(png)
  })
})
