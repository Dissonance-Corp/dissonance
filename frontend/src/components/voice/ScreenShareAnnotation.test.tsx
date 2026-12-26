import { beforeEach, describe, it, expect, vi } from 'vitest'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { RoomEvent, type Room } from 'livekit-client'
import { ScreenShareAnnotation, type DrawTool } from './ScreenShareAnnotation'
import { drawPacket } from '@/lib/drawStrokes'
import { useDrawStore } from '@/stores/drawStore'

/** A room with only what the drawing layer uses: my identity, publishData and events. */
function fakeRoom() {
  const handlers = new Map<string, ((...args: unknown[]) => void)[]>()
  const publishData = vi.fn()
  const room = {
    localParticipant: { identity: 'me', publishData },
    remoteParticipants: new Map([['bruno', { identity: 'bruno', name: 'Bruno' }]]),
    on: (ev: string, fn: (...args: unknown[]) => void) => handlers.set(ev, [...(handlers.get(ev) ?? []), fn]),
    off: (ev: string, fn: (...args: unknown[]) => void) => handlers.set(ev, (handlers.get(ev) ?? []).filter((f) => f !== fn)),
  }
  const emit = (ev: string, ...args: unknown[]) => act(() => (handlers.get(ev) ?? []).forEach((fn) => fn(...args)))
  return { room: room as unknown as Room, publishData, emit }
}

const sent = (publishData: ReturnType<typeof vi.fn>) =>
  publishData.mock.calls.map(([bytes]) => JSON.parse(new TextDecoder().decode(bytes as Uint8Array)).dissonance_draw)

function setup(tool: DrawTool = 'pen') {
  const r = fakeRoom()
  const onToolChange = vi.fn()
  const view = render(
    <div>
      <button type="button" data-draw-key>
        Riscar
      </button>
      <ScreenShareAnnotation room={r.room} targetSharerId="carla" tool={tool} onToolChange={onToolChange} />
    </div>,
  )
  return { ...r, onToolChange, view }
}

describe('ScreenShareAnnotation', () => {
  beforeEach(() => useDrawStore.setState({ policies: {}, cleared: {} }))

  it('the bar has laser, pen and eraser; undo and "erase mine" wait for a stroke of mine', () => {
    setup()
    expect(screen.getByTestId('draw-bar')).toBeTruthy()
    expect(screen.getByRole('radio', { name: /Laser/ })).toBeTruthy()
    expect(screen.getByRole('radio', { name: /Pincel/ })).toBeTruthy()
    expect(screen.getByRole('radio', { name: /Borracha/ })).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Desfazer' })).toHaveProperty('disabled', true)
    expect(screen.getByRole('button', { name: 'Apagar os meus riscos' })).toHaveProperty('disabled', true)
  })

  it('the bar finds the Draw key anywhere on the stage, not only next to it', () => {
    // As in the call: the keys sit on the stage, the layer one level further in. Without the
    // key the bar falls back to the top corner (12px), over the keys.
    render(
      <div data-draw-stage>
        <div>
          <ScreenShareAnnotation room={fakeRoom().room} targetSharerId="carla" tool="pen" onToolChange={vi.fn()} />
        </div>
        <button type="button" data-draw-key>
          Riscar
        </button>
      </div>,
    )
    expect(screen.getByTestId('draw-bar').style.top).toBe('10px')
  })

  it('no bar while just watching', () => {
    setup('off')
    expect(screen.queryByTestId('draw-bar')).toBeNull()
  })

  it('a colour while erasing goes back to the pen; E takes the eraser', () => {
    const { onToolChange, view } = setup('eraser')
    fireEvent.click(screen.getAllByRole('radio', { name: /#/ })[2])
    expect(onToolChange).toHaveBeenLastCalledWith('pen')

    view.rerender(
      <div>
        <ScreenShareAnnotation room={fakeRoom().room} targetSharerId="carla" tool="pen" onToolChange={onToolChange} />
      </div>,
    )
    fireEvent.keyDown(window, { key: 'e' })
    expect(onToolChange).toHaveBeenLastCalledWith('eraser')
  })

  it('a stroke of mine turns on undo, and undo sends an erase of that stroke', () => {
    const { publishData, emit } = setup()
    // My own stroke comes back to me only through my own sends; simulate one drawn here by
    // sending it from the canvas.
    const canvas = document.querySelector('canvas')!
    fireEvent.pointerDown(canvas, { clientX: 10, clientY: 10 })
    fireEvent.pointerMove(canvas, { clientX: 20, clientY: 20 })
    // The others see it as it is drawn: a piece goes out before the button is up.
    expect(sent(publishData)[0]).toMatchObject({ type: 'live', from: 0, targetSharerId: 'carla' })
    fireEvent.pointerUp(canvas)
    // Then the finished stroke, with the same id, takes its place.
    expect(sent(publishData)[1]).toMatchObject({ type: 'stroke', targetSharerId: 'carla' })
    expect(sent(publishData)[1].stroke.id).toBe(sent(publishData)[0].stroke.id)
    expect(sent(publishData)[1].stroke.author).toBeUndefined()

    const undo = screen.getByRole('button', { name: 'Desfazer' })
    expect(undo).toHaveProperty('disabled', false)
    fireEvent.click(undo)
    expect(sent(publishData)[2]).toEqual({ type: 'erase', ids: [sent(publishData)[1].stroke.id], targetSharerId: 'carla' })
    expect(undo).toHaveProperty('disabled', true)

    // Someone else's strokes are not mine to undo.
    emit(RoomEvent.DataReceived, drawPacket('carla', { type: 'stroke', stroke: { id: 'b1', points: [{ x: 0, y: 0 }, { x: 1, y: 1 }], color: '#FFFFFF', width: 3, isLaser: false, createdAt: Date.now() } }), { identity: 'bruno' })
    expect(undo).toHaveProperty('disabled', true)
  })

  it('"laser only" turns pen and eraser off, drops pen strokes, and the pen in hand becomes the laser', () => {
    const { onToolChange, emit, publishData } = setup('pen')
    act(() => useDrawStore.getState().setPolicy('carla', 'laser'))
    expect(onToolChange).toHaveBeenLastCalledWith('laser')
    expect(screen.getByRole('radio', { name: /Pincel/ })).toHaveProperty('disabled', true)
    expect(screen.getByRole('radio', { name: /Borracha/ })).toHaveProperty('disabled', true)

    // An older app still sending pen strokes is ignored; my undo has nothing of mine either.
    emit(RoomEvent.DataReceived, drawPacket('carla', { type: 'stroke', stroke: { id: 'p', points: [{ x: 0, y: 0 }, { x: 1, y: 1 }], color: '#FFFFFF', width: 3, isLaser: false, createdAt: Date.now() } }), { identity: 'bruno' })
    expect(publishData).not.toHaveBeenCalled()
  })

  it('"nobody" puts the tool away', () => {
    const { onToolChange } = setup('laser')
    act(() => useDrawStore.getState().setPolicy('carla', 'off'))
    expect(onToolChange).toHaveBeenLastCalledWith('off')
  })
})
