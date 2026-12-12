import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { del, get, json, put } from '@/auth/client'
import { isIos, keyBytes, pushState, sameKey, type PushState } from '@/lib/push'

type PushKey = { public_key: string | null }

const keyKey = ['auth', 'push']
const subscriptionKey = ['push', 'subscription']

const supported = () => typeof navigator !== 'undefined' && 'serviceWorker' in navigator && typeof PushManager !== 'undefined' && typeof Notification !== 'undefined'

const standalone = () => window.matchMedia('(display-mode: standalone)').matches || (navigator as { standalone?: boolean }).standalone === true

async function current(): Promise<PushSubscription | null> {
  if (!supported()) return null
  const registration = await navigator.serviceWorker.getRegistration()
  return (await registration?.pushManager.getSubscription()) ?? null
}

const registered = (subscription: PushSubscription) => {
  const { endpoint, keys } = subscription.toJSON()
  return put('/auth/me/push/devices', { endpoint, keys: { p256dh: keys?.p256dh, auth: keys?.auth } })
}

export async function reconcileDevice(): Promise<boolean> {
  const subscription = await current()
  if (!subscription) return false
  const { public_key } = await json<PushKey>(await get('/auth/me/push'))
  if (Notification.permission === 'denied' || !sameKey(subscription.options.applicationServerKey, public_key)) {
    await leaveDevice()
    return false
  }
  await registered(subscription)
  return true
}

export async function leaveDevice() {
  const subscription = await current()
  if (!subscription) return
  try {
    await del('/auth/me/push/devices', { endpoint: subscription.endpoint })
  } finally {
    await subscription.unsubscribe()
  }
}

export function usePushState(): { state: PushState | null; enable: () => Promise<void>; disable: () => Promise<void>; pending: boolean } {
  const client = useQueryClient()
  const key = useQuery({
    queryKey: keyKey,
    staleTime: 60_000,
    queryFn: async () => json<PushKey>(await get('/auth/me/push')),
  })
  const subscription = useQuery({
    queryKey: subscriptionKey,
    staleTime: 60_000,
    queryFn: reconcileDevice,
  })

  const refresh = () => client.invalidateQueries({ queryKey: subscriptionKey })

  const enabling = useMutation({
    mutationFn: async () => {
      const publicKey = key.data?.public_key
      if (!publicKey) throw new Error('Pages are not configured on this server')
      if ((await Notification.requestPermission()) !== 'granted') throw new Error('Notifications are blocked for this site')
      const registration = await navigator.serviceWorker.getRegistration()
      if (!registration) throw new Error('The service worker is not active')
      const made = await registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: keyBytes(publicKey) })
      try {
        await registered(made)
      } catch (error) {
        await made.unsubscribe()
        throw error
      }
    },
    onSettled: refresh,
  })

  const disabling = useMutation({
    mutationFn: leaveDevice,
    onSettled: refresh,
  })

  if (key.data === undefined || subscription.data === undefined) {
    return { state: null, enable: enabling.mutateAsync, disable: disabling.mutateAsync, pending: false }
  }
  const state = pushState({
    supported: supported(),
    ios: isIos(navigator.platform, navigator.maxTouchPoints, navigator.userAgent),
    standalone: standalone(),
    publicKey: key.data.public_key,
    permission: supported() ? Notification.permission : 'default',
    subscribed: subscription.data,
  })
  return { state, enable: enabling.mutateAsync, disable: disabling.mutateAsync, pending: enabling.isPending || disabling.isPending }
}
