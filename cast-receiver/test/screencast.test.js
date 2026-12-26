import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { createScreenReceiver, NAMESPACE, SENDER_GONE_MS, PLAYOUT_DELAY_S } from '../receiver/js/screencast.js'

const GRANT = { token: 'lk-jwt', url: 'wss://lk.test', room: 'room-1', identity: 'viewer-1' }

function setup({ grant = GRANT, authorizeStatus = 200, connect } = {}) {
  const log = { ui: [], fetches: [], listeners: {}, rooms: [], mixer: [], started: null, stopped: 0, timers: [] }
  const senders = { list: [{}] }

  const context = {
    addCustomMessageListener(ns, fn) {
      log.listeners[ns] = fn
    },
    addEventListener(name, fn) {
      log.listeners[name] = fn
    },
    getSenders: () => senders.list,
    start(options) {
      log.started = options
    },
    stop() {
      log.stopped++
    },
  }
  function CastReceiverOptions() {}
  const cast = {
    framework: {
      CastReceiverContext: { getInstance: () => context },
      CastReceiverOptions,
      system: { MessageType: { JSON: 'JSON' }, EventType: { SENDER_DISCONNECTED: 'SD', SHUTDOWN: 'SH' } },
    },
  }

  class Room {
    constructor(options) {
      this.options = options
      this.handlers = {}
      this.remoteParticipants = new Map()
      this.disconnected = false
      log.rooms.push(this)
    }
    on(ev, fn) {
      this.handlers[ev] = fn
    }
    async connect(url, token, options) {
      this.connectedWith = { url, token }
      this.connectOptions = options
      if (connect) await connect(this)
    }
    async disconnect() {
      this.disconnected = true
    }
  }
  const livekit = { Room, RoomEvent: { TrackPublished: 'pub', TrackSubscribed: 'sub', TrackUnsubscribed: 'unsub', Disconnected: 'disc' } }

  const video = {}
  const ui = {
    showWaiting: () => log.ui.push('waiting'),
    showWaitingShare: () => log.ui.push('waitingShare'),
    showLoading: () => log.ui.push('loading'),
    showPlaying: () => log.ui.push('playing'),
    showError: (key) => log.ui.push('error:' + key),
  }
  const mixer = {
    add: (key, track) => log.mixer.push(['add', key, track]),
    remove: (key) => log.mixer.push(['remove', key]),
    clear: () => log.mixer.push(['clear']),
  }

  const fetchImpl = async (url, init) => {
    log.fetches.push({ url, init })
    return { ok: authorizeStatus === 200, status: authorizeStatus, json: async () => grant }
  }

  const receiver = createScreenReceiver({
    cast,
    apiBase: 'https://api.test/',
    fetchImpl,
    livekit,
    video,
    mixer,
    ui,
    setTimeoutFn: (fn, ms) => log.timers.push({ fn, ms }),
  })
  return { receiver, log, video, senders }
}

function track(source, sid = source) {
  return {
    source,
    sid,
    attachedTo: null,
    detached: false,
    playoutDelay: undefined,
    setPlayoutDelay(seconds) {
      this.playoutDelay = seconds
    },
    attach(el) {
      this.attachedTo = el
    },
    detach() {
      this.detached = true
    },
  }
}

/** Uma publicação remota (ainda sem faixa): o que a TV pede ou dispensa com `setSubscribed`. */
function publication(source, isDesired = false) {
  return {
    source,
    isDesired,
    asked: [],
    setSubscribed(value) {
      this.asked.push(value)
      this.isDesired = value
    },
  }
}

const launchMsg = (launchToken) => ({ data: { type: 'launch', launchToken } })
const settle = () => new Promise((r) => setImmediate(r))

describe('start', () => {
  it('registers its namespace and starts without the default player or idle timeout', () => {
    const { receiver, log } = setup()
    receiver.start()
    assert.ok(log.listeners[NAMESPACE])
    assert.equal(log.started.skipPlayersLoad, true)
    assert.equal(log.started.disableIdleTimeout, true)
    assert.equal(log.started.customNamespaces[NAMESPACE], 'JSON')
    assert.deepEqual(log.ui, ['waiting'])
  })

  it('stops the app when the last sender is gone for a while, but not while there is one', () => {
    const { receiver, log, senders } = setup()
    receiver.start()
    log.listeners.SD()
    assert.equal(log.timers[0].ms, SENDER_GONE_MS)

    log.timers[0].fn()
    assert.equal(log.stopped, 0)

    senders.list = []
    log.timers[0].fn()
    assert.equal(log.stopped, 1)
  })
})

describe('launch', () => {
  it('trades the launch token for the LiveKit credentials and joins as a viewer', async () => {
    const { receiver, log } = setup()
    receiver.start()
    log.listeners[NAMESPACE](launchMsg('tok-1'))
    await settle()

    assert.equal(log.fetches[0].url, 'https://api.test/api/screen-cast/receiver/authorize')
    assert.equal(log.fetches[0].init.method, 'POST')
    assert.deepEqual(JSON.parse(log.fetches[0].init.body), { launch_token: 'tok-1' })
    assert.deepEqual(log.rooms[0].connectedWith, { url: 'wss://lk.test', token: 'lk-jwt' })
    assert.deepEqual(log.ui.slice(-2), ['loading', 'waitingShare'])
  })

  it('upgrades an https LiveKit address to wss and refuses an insecure one', async () => {
    let s = setup({ grant: { ...GRANT, url: 'https://lk.test' } })
    await s.receiver.launch('t')
    assert.equal(s.log.rooms[0].connectedWith.url, 'wss://lk.test')

    s = setup({ grant: { ...GRANT, url: 'ws://lk.test' } })
    await s.receiver.launch('t')
    assert.equal(s.log.rooms.length, 0)
    assert.equal(s.log.ui.at(-1), 'error:loadFailed')
  })

  it('shows an error when the backend refuses the token, and does not join', async () => {
    const { receiver, log } = setup({ authorizeStatus: 401 })
    await receiver.launch('bad')
    assert.equal(log.rooms.length, 0)
    assert.equal(log.ui.at(-1), 'error:loadFailed')
  })

  it('shows an error when the grant is malformed', async () => {
    const { receiver, log } = setup({ grant: { nope: true } })
    await receiver.launch('t')
    assert.equal(log.ui.at(-1), 'error:loadFailed')
  })

  it('leaves the room and shows an error when connecting fails', async () => {
    const { receiver, log } = setup({
      connect: async () => {
        throw new Error('boom')
      },
    })
    await receiver.launch('t')
    assert.equal(log.rooms[0].disconnected, true)
    assert.equal(log.ui.at(-1), 'error:loadFailed')
  })

  it('ignores the same token twice and messages that are not a launch', async () => {
    const { receiver, log } = setup()
    receiver.onMessage(launchMsg('same'))
    await settle()
    receiver.onMessage(launchMsg('same'))
    receiver.onMessage({ data: { type: 'other', launchToken: 'x' } })
    receiver.onMessage({ data: { type: 'launch', launchToken: '' } })
    receiver.onMessage({ data: { type: 'launch', launchToken: 42 } })
    receiver.onMessage(undefined)
    await settle()
    assert.equal(log.fetches.length, 1)
  })

  it('a new token replaces the previous room', async () => {
    const { receiver, log } = setup()
    await receiver.launch('a')
    await receiver.launch('b')
    assert.equal(log.rooms.length, 2)
    assert.equal(log.rooms[0].disconnected, true)
    assert.equal(log.rooms[1].disconnected, false)
  })
})

describe('tracks', () => {
  async function joined() {
    const s = setup()
    await s.receiver.launch('t')
    return { ...s, room: s.log.rooms[0] }
  }

  it('plays the shared screen on the video element and hides the overlay', async () => {
    const { room, video, log } = await joined()
    const screen = track('screen_share')
    room.handlers.sub(screen, {}, { identity: 'someone' })
    assert.equal(screen.attachedTo, video)
    assert.equal(log.ui.at(-1), 'playing')
  })

  it('plays the shared screen sound and other people\'s voices', async () => {
    const { room, log } = await joined()
    const sound = track('screen_share_audio', 'sid-s')
    const voice = track('microphone', 'sid-v')
    room.handlers.sub(sound, {}, { identity: 'someone' })
    room.handlers.sub(voice, {}, { identity: 'other' })
    assert.deepEqual(log.mixer.filter((m) => m[0] === 'add').map((m) => m[1]), ['sid-s', 'sid-v'])
  })

  it('does not play back the viewer\'s own microphone (echo)', async () => {
    const { room, log } = await joined()
    room.handlers.sub(track('microphone', 'mine'), {}, { identity: GRANT.identity })
    assert.equal(log.mixer.some((m) => m[0] === 'add'), false)
  })

  it('ignores the camera', async () => {
    const { room, log, video } = await joined()
    const cam = track('camera')
    room.handlers.sub(cam, {}, { identity: 'x' })
    assert.equal(cam.attachedTo, null)
    assert.notEqual(video.attached, true)
    assert.equal(log.mixer.some((m) => m[0] === 'add'), false)
  })

  it('goes back to waiting when the share ends, and drops an audio track by its sid', async () => {
    const { room, log } = await joined()
    const screen = track('screen_share')
    room.handlers.sub(screen, {}, { identity: 'x' })
    room.handlers.unsub(screen)
    assert.equal(screen.detached, true)
    assert.equal(log.ui.at(-1), 'waitingShare')

    room.handlers.unsub(track('screen_share_audio', 'sid-s'))
    assert.deepEqual(log.mixer.at(-1), ['remove', 'sid-s'])
  })

  it('asks for a share that started before the TV joined', async () => {
    const screen = publication('screen_share')
    const s = setup({
      connect: async (room) => {
        room.remoteParticipants.set('p', { identity: 'p', trackPublications: new Map([['t', screen]]) })
      },
    })
    await s.receiver.launch('t')
    assert.deepEqual(screen.asked, [true])
  })

  it('shows "revoked" when the room drops, and clears the sound', async () => {
    const { room, log } = await joined()
    room.handlers.disc()
    assert.equal(log.ui.at(-1), 'error:revoked')
    assert.deepEqual(log.mixer.at(-1), ['clear'])
  })

  it('stays quiet about a room it already left on purpose', async () => {
    const { receiver, log } = setup()
    await receiver.launch('a')
    const old = log.rooms[0]
    await receiver.launch('b')
    const before = log.ui.length
    old.handlers.disc()
    assert.equal(log.ui.length, before)
  })
})

describe('data saving: only what the TV plays is downloaded', () => {
  it('joins without subscribing to everything', async () => {
    const { receiver, log } = setup()
    await receiver.launch('t')
    assert.deepEqual(log.rooms[0].connectOptions, { autoSubscribe: false })
  })

  async function joinWith(grant, publications) {
    const s = setup({
      grant,
      connect: async (room) => {
        for (const [identity, pubs] of Object.entries(publications)) {
          room.remoteParticipants.set(identity, { identity, trackPublications: new Map(pubs.map((p, i) => [i, p])) })
        }
      },
    })
    await s.receiver.launch('t')
    return s
  }

  it('asks for the screen, its sound and the voices, and never for a camera', async () => {
    const screen = publication('screen_share')
    const sound = publication('screen_share_audio')
    const voice = publication('microphone')
    const camera = publication('camera')
    await joinWith(GRANT, { a: [screen, sound, voice, camera] })
    assert.deepEqual([screen.asked, sound.asked, voice.asked, camera.asked], [[true], [true], [true], []])
  })

  it('does not ask for the viewer\'s own microphone (echo)', async () => {
    const mine = publication('microphone')
    await joinWith(GRANT, { [GRANT.identity]: [mine] })
    assert.deepEqual(mine.asked, [])
  })

  it('with a sharer named, plays only that person\'s screen and sound, not other lives', async () => {
    const wanted = [publication('screen_share'), publication('screen_share_audio')]
    const other = [publication('screen_share'), publication('screen_share_audio')]
    const otherVoice = publication('microphone')
    await joinWith({ ...GRANT, sharer: 'streamer' }, { streamer: wanted, intruder: [...other, otherVoice] })
    assert.deepEqual(wanted.map((p) => p.asked), [[true], [true]])
    assert.deepEqual(other.map((p) => p.asked), [[], []])
    // The call's voices keep playing whoever is talking.
    assert.deepEqual(otherVoice.asked, [true])
  })

  it('with no sharer named, any live is played', async () => {
    const screen = publication('screen_share')
    await joinWith({ ...GRANT, sharer: null }, { anyone: [screen] })
    assert.deepEqual(screen.asked, [true])
  })

  it('asks for what is published after the TV joined, by the same rules', async () => {
    const { receiver, log } = setup({ grant: { ...GRANT, sharer: 'streamer' } })
    await receiver.launch('t')
    const room = log.rooms[0]

    const mine = publication('screen_share')
    room.handlers.pub(mine, { identity: 'streamer' })
    const theirs = publication('screen_share')
    room.handlers.pub(theirs, { identity: 'someone-else' })
    const camera = publication('camera')
    room.handlers.pub(camera, { identity: 'streamer' })

    assert.deepEqual([mine.asked, theirs.asked, camera.asked], [[true], [], []])
  })

  it('does not ask again for what is already as wanted', async () => {
    const { receiver, log } = setup()
    await receiver.launch('t')
    const already = publication('screen_share', true)
    log.rooms[0].handlers.pub(already, { identity: 'x' })
    assert.deepEqual(already.asked, [])
  })

  it('ignores a publication from a room it already left', async () => {
    const { receiver, log } = setup()
    await receiver.launch('a')
    const old = log.rooms[0]
    await receiver.launch('b')
    const late = publication('screen_share')
    old.handlers.pub(late, { identity: 'x' })
    assert.deepEqual(late.asked, [])
  })
})

describe('smooth playback', () => {
  it('asks the browser for a small playout delay on the picture and on every sound', async () => {
    const { room, } = await (async () => {
      const s = setup()
      await s.receiver.launch('t')
      return { room: s.log.rooms[0] }
    })()
    const tracks = [track('screen_share'), track('screen_share_audio', 'a'), track('microphone', 'b')]
    tracks.forEach((t) => room.handlers.sub(t, {}, { identity: 'someone' }))
    assert.deepEqual(tracks.map((t) => t.playoutDelay), [PLAYOUT_DELAY_S, PLAYOUT_DELAY_S, PLAYOUT_DELAY_S])
  })

  it('plays normally on a browser that does not know the playout delay', async () => {
    const s = setup()
    await s.receiver.launch('t')
    const screen = track('screen_share')
    delete screen.setPlayoutDelay
    s.log.rooms[0].handlers.sub(screen, {}, { identity: 'someone' })
    assert.equal(screen.attachedTo, s.video)
  })

  it('plays normally when setting the playout delay throws', async () => {
    const s = setup()
    await s.receiver.launch('t')
    const sound = track('screen_share_audio', 'a')
    sound.setPlayoutDelay = () => {
      throw new Error('unsupported')
    }
    s.log.rooms[0].handlers.sub(sound, {}, { identity: 'someone' })
    assert.deepEqual(s.log.mixer.at(-1)[0], 'add')
  })
})
