import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { AvatarCropDialog } from './AvatarCropDialog'

const drawn: unknown[][] = []

beforeEach(() => {
  drawn.length = 0
  URL.createObjectURL = vi.fn(() => 'blob:foto')
  URL.revokeObjectURL = vi.fn()
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    drawImage: (...args: unknown[]) => drawn.push(args.slice(1)),
  } as never)
  vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation((done) => done(new Blob(['x'], { type: 'image/webp' })))
})

afterEach(() => vi.restoreAllMocks())

function open(props: Partial<Parameters<typeof AvatarCropDialog>[0]> = {}) {
  const calls = { onCancel: vi.fn(), onApply: vi.fn(async () => undefined), onUnreadable: vi.fn() }
  render(<AvatarCropDialog file={new File(['x'], 'foto.png', { type: 'image/png' })} {...calls} {...props} />)
  const image = screen.getByTestId('avatar-crop').querySelector('img')!
  return { ...calls, image }
}

/** The picture arrives, 800 x 400. */
function load(image: HTMLImageElement) {
  Object.defineProperties(image, { naturalWidth: { value: 800 }, naturalHeight: { value: 400 } })
  fireEvent.load(image)
}

const apply = () => screen.getByRole('button', { name: 'Aplicar' })

describe('AvatarCropDialog', () => {
  it('cuts the middle square of the picture, unless it is moved', async () => {
    const { image, onApply } = open()
    expect(apply()).toBeDisabled()
    load(image)
    await userEvent.click(apply())

    await waitFor(() => expect(onApply).toHaveBeenCalledTimes(1))
    expect(drawn).toEqual([[200, 0, 400, 400, 0, 0, 400, 400]])
    expect((onApply.mock.calls as unknown as [File][])[0][0]).toMatchObject({ name: 'avatar.webp', type: 'image/webp' })
  })

  it('zoom, then keyboard, move what is cut', async () => {
    const { image, onApply } = open()
    load(image)
    fireEvent.change(screen.getByRole('slider', { name: 'Zoom' }), { target: { value: '200' } })
    // 8 px on screen are 200/224 of a pixel each.
    fireEvent.keyDown(screen.getByTestId('avatar-crop-stage'), { key: 'ArrowRight' })
    await userEvent.click(apply())

    await waitFor(() => expect(onApply).toHaveBeenCalled())
    const [x, y, side] = drawn[0] as number[]
    expect(x).toBeCloseTo(300 + (8 * 200) / 224)
    expect([y, side]).toEqual([100, 200])
  })

  it('a failed upload keeps the dialog open, to try again', async () => {
    const onApply = vi.fn().mockRejectedValueOnce(new Error('no')).mockResolvedValue(undefined)
    const { image } = open({ onApply })
    load(image)
    await userEvent.click(apply())
    await waitFor(() => expect(apply()).toBeEnabled())
    await userEvent.click(apply())
    expect(onApply).toHaveBeenCalledTimes(2)
  })

  it('says when the picture cannot be opened', () => {
    const { image, onUnreadable } = open()
    act(() => void fireEvent.error(image))
    expect(onUnreadable).toHaveBeenCalledTimes(1)
  })

  it('cancels without cutting anything', async () => {
    const { image, onCancel, onApply } = open()
    load(image)
    await userEvent.click(screen.getByRole('button', { name: 'Cancelar' }))
    expect(onCancel).toHaveBeenCalledTimes(1)
    expect(onApply).not.toHaveBeenCalled()
  })
})
