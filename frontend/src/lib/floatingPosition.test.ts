import { describe, expect, it } from 'vitest'
import { clampPosition } from './floatingPosition'

describe('clampPosition', () => {
  it('mantém a posição quando a janela cabe na área', () => {
    expect(clampPosition(120, 80, 400, 225, 1280, 800)).toEqual({ left: 120, top: 80 })
  })

  it('não deixa a janela passar de nenhuma borda', () => {
    expect(clampPosition(-50, -10, 400, 225, 1280, 800)).toEqual({ left: 0, top: 0 })
    expect(clampPosition(2000, 900, 400, 225, 1280, 800)).toEqual({ left: 880, top: 575 })
  })

  it('cola no canto superior esquerdo quando a janela é maior que a área', () => {
    expect(clampPosition(40, 40, 400, 225, 300, 200)).toEqual({ left: 0, top: 0 })
  })
})
