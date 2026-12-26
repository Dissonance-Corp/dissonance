import { describe, it, expect, afterEach } from 'vitest'
import i18n from '@/i18n'
import { translateApiError } from './apiErrors'

describe('translateApiError', () => {
  it('translates known backend messages regardless of case', () => {
    expect(translateApiError('invite expired or exhausted', 'x')).toBe(
      'Convite expirado ou já usado o máximo de vezes'
    )
    expect(translateApiError('User not found', 'x')).toBe('Usuário não encontrado')
  })

  it('uses the fallback when there is no message', () => {
    expect(translateApiError(undefined, 'Falhou')).toBe('Falhou')
    expect(translateApiError('', 'Falhou')).toBe('Falhou')
  })

  it('turns bare HTTP status errors into the fallback plus the code', () => {
    expect(translateApiError('HTTP 500', 'Falha ao criar servidor')).toBe('Falha ao criar servidor (erro 500)')
  })

  describe('in English', () => {
    afterEach(() => void i18n.changeLanguage('pt-BR'))

    it('follows the UI language', async () => {
      await i18n.changeLanguage('en')
      expect(translateApiError('User not found', 'x')).toBe('User not found')
      expect(translateApiError('banned', 'x')).toBe("You've been banned from this server")
      expect(translateApiError('HTTP 404', 'Failed')).toBe('Failed (error 404)')
    })
  })

  it('shows unknown messages unchanged', () => {
    expect(translateApiError('algo inesperado', 'x')).toBe('algo inesperado')
  })
})
