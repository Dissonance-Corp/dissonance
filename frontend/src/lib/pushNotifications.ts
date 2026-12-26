/**
 * Push de mensagens no app Android (Capacitor + Firebase Cloud Messaging).
 *
 * No app, o WebView não tem `Notification` e o socket cai com o app fechado. O
 * aparelho pega um token FCM, o servidor guarda (POST /api/me/push-token) e envia
 * os avisos por lá. Só roda dentro do app; no navegador e no desktop não faz nada.
 *
 * Como o site é carregado do servidor, o Capacitor injeta `window.Capacitor` e os
 * plugins em tempo de execução; nada de `@capacitor/*` entra no bundle.
 */
import i18n from '@/i18n'

interface PluginListenerHandle {
  remove: () => Promise<void>
}

interface PushNotificationsPlugin {
  checkPermissions: () => Promise<{ receive: string }>
  requestPermissions: () => Promise<{ receive: string }>
  register: () => Promise<void>
  createChannel?: (channel: {
    id: string
    name: string
    description?: string
    sound?: string
    importance: number
    visibility?: number
    vibration?: boolean
  }) => Promise<void>
  addListener: (
    event: string,
    cb: (payload: never) => void,
  ) => Promise<PluginListenerHandle> | PluginListenerHandle
}

interface AppPlugin {
  addListener: (
    event: 'appStateChange',
    cb: (state: { isActive: boolean }) => void,
  ) => Promise<PluginListenerHandle> | PluginListenerHandle
  getInfo?: () => Promise<{ build?: string }>
}

interface PushBridge {
  isNativePlatform?: () => boolean
  getPlatform?: () => string
  Plugins?: { PushNotifications?: PushNotificationsPlugin; App?: AppPlugin }
}

/**
 * Id do canal de notificação do Android; o servidor manda o push neste canal (Fcm).
 * O Android não deixa mudar o som de um canal já criado, então o canal com o som do
 * Dissonance tem id novo (o antigo era `messages`).
 */
export const MESSAGES_CHANNEL_ID = 'messages_v2'

/** Arquivo em `res/raw` do app (sem extensão): o som das notificações do Dissonance. */
export const NOTIFICATION_SOUND = 'dissonance_notify'

/** Primeiro APK que traz o arquivo de som (`versionCode` em `mobile/android/app/build.gradle`). */
const SOUND_MIN_BUILD = 2

export interface PushAction {
  notification?: { data?: Record<string, unknown> }
}

const TOKEN_KEY = 'dissonance:pushToken'

function plugin(win: { Capacitor?: unknown } = window): PushNotificationsPlugin | null {
  const cap = win.Capacitor as PushBridge | undefined
  if (cap?.isNativePlatform?.() !== true || cap.getPlatform?.() !== 'android') return null
  return cap.Plugins?.PushNotifications ?? null
}

/** True quando o app Android tem o plugin de push. */
export function isPushAvailable(win: { Capacitor?: unknown } = window): boolean {
  return plugin(win) !== null
}

/**
 * Caminho interno (`/app/...`) vindo de uma notificação tocada, ou null.
 * O servidor só manda caminhos do próprio app; qualquer outra coisa é ignorada, para
 * uma notificação nunca levar o app para outro site.
 */
export function pathFromAction(action: PushAction): string | null {
  const url = action.notification?.data?.url
  if (typeof url !== 'string') return null
  return /^\/app\/[A-Za-z0-9/_-]*$/.test(url) ? url : null
}

async function postToken(method: 'POST' | 'DELETE', token: string): Promise<boolean> {
  const res = await fetch('/api/me/push-token', {
    method,
    headers: { 'Content-Type': 'application/json' },
    credentials: 'include',
    body: JSON.stringify({ token }),
  })
  return res.ok
}

/**
 * Pede permissão, pega o token do aparelho e registra no servidor. Devolve uma função
 * que desfaz os listeners. `onOpen` recebe o caminho da conversa quando o usuário toca
 * numa notificação.
 */
export async function startPush(
  onOpen: (path: string) => void,
  win: Window = window,
): Promise<() => void> {
  const push = plugin(win)
  if (!push) return () => {}

  let permission = await push.checkPermissions()
  if (permission.receive === 'prompt' || permission.receive === 'prompt-with-rationale') {
    permission = await push.requestPermissions()
  }
  if (permission.receive !== 'granted') return () => {}

  // Sem canal próprio o Android usa um canal padrão de importância baixa (sem banner
  // nem som). Importância 4 = alta: aparece por cima de outros apps, como o Discord.
  // O canal só nasce num APK que já tem o arquivo de som: um canal criado sem ele
  // ficaria para sempre com o som padrão, mesmo depois de atualizar o app.
  try {
    if (await appHasSound(win)) {
      await push.createChannel?.({
        id: MESSAGES_CHANNEL_ID,
        name: i18n.t('notif.pushChannel'),
        description: i18n.t('notif.pushChannelHint'),
        sound: NOTIFICATION_SOUND,
        importance: 4,
        visibility: 1,
        vibration: true,
      })
    }
  } catch (err) {
    console.warn('Push channel setup failed:', err)
  }

  const handles: PluginListenerHandle[] = []
  const listen = async (event: string, cb: (payload: never) => void) => {
    handles.push(await push.addListener(event, cb))
  }

  await listen('registration', ((t: { value: string }) => {
    void postToken('POST', t.value).then((ok) => {
      if (ok) win.localStorage.setItem(TOKEN_KEY, t.value)
    })
  }) as (payload: never) => void)

  await listen('pushNotificationActionPerformed', ((action: PushAction) => {
    const path = pathFromAction(action)
    if (path) onOpen(path)
  }) as (payload: never) => void)

  await push.register()
  return () => handles.forEach((h) => void h.remove())
}

/** True quando o APK instalado já traz o som das notificações. */
async function appHasSound(win: Window): Promise<boolean> {
  const app = (win.Capacitor as PushBridge | undefined)?.Plugins?.App
  const info = await app?.getInfo?.()
  return Number(info?.build) >= SOUND_MIN_BUILD
}

/**
 * Avisa quando o app do celular vai para segundo plano (`false`) ou volta (`true`).
 * O servidor só manda push para quem não está com o app em uso; sem isso, o socket
 * aberto em segundo plano faria o usuário parecer "online" e ele não seria avisado.
 * Fora do app não faz nada. Devolve uma função que desfaz o listener.
 */
export function watchAppActive(onChange: (active: boolean) => void, win: Window = window): () => void {
  const cap = win.Capacitor as PushBridge | undefined
  if (cap?.isNativePlatform?.() !== true || cap.getPlatform?.() !== 'android') return () => {}

  const handles: PluginListenerHandle[] = []
  let removed = false
  const track = (h: PluginListenerHandle) => (removed ? void h.remove() : handles.push(h))

  const app = cap.Plugins?.App
  if (app) {
    void Promise.resolve(app.addListener('appStateChange', (s) => onChange(s.isActive))).then(track)
  }

  const onVisibility = () => onChange(win.document.visibilityState === 'visible')
  win.document.addEventListener('visibilitychange', onVisibility)

  return () => {
    removed = true
    win.document.removeEventListener('visibilitychange', onVisibility)
    handles.forEach((h) => void h.remove())
  }
}

/** Tira o token deste aparelho do servidor (ao sair da conta). Nunca atrapalha o logout. */
export async function stopPush(win: Window = window): Promise<void> {
  const token = win.localStorage.getItem(TOKEN_KEY)
  if (!token) return
  try {
    await postToken('DELETE', token)
  } catch {
    // Sem rede: o servidor limpa o token quando o FCM disser que ele não existe mais.
  }
  win.localStorage.removeItem(TOKEN_KEY)
}
