const OWN = 'ferristrace-'
const SHELL = `${OWN}shell-v3`
const DATA = `${OWN}data-v1`
const BASE = new URL('./', self.location.href).pathname
const OFFLINE = `${BASE}offline.html`
const APP = `${BASE}index.html`
const ICON = `${BASE}icon-192.png`
const KEPT = [OFFLINE, ICON]
const STORED_AT = 'x-ferristrace-stored-at'
const KEPT_DATA = /^(auth\/me$|api\/orgs\/[^/]+\/(incidents|members|pages)(\/|$))/

self.addEventListener('install', (event) => {
  event.waitUntil(caches.open(SHELL).then((cache) => cache.addAll(KEPT)).then(() => self.skipWaiting()))
})

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys()
      .then((names) => Promise.all(names.filter((name) => name.startsWith(OWN) && name !== SHELL && name !== DATA).map((name) => caches.delete(name))))
      .then(() => self.clients.claim()),
  )
})

self.addEventListener('message', (event) => {
  if (event.data === 'forget-data') event.waitUntil(caches.delete(DATA))
})

async function stamped(response) {
  const headers = new Headers(response.headers)
  headers.set(STORED_AT, String(Date.now()))
  return new Response(await response.clone().blob(), { status: response.status, statusText: response.statusText, headers })
}

async function navigate(request) {
  try {
    const response = await fetch(request)
    if (response.ok) {
      const cache = await caches.open(SHELL)
      await cache.put(APP, response.clone())
    }
    return response
  } catch {
    return (await caches.match(APP)) ?? (await caches.match(OFFLINE))
  }
}

async function asset(request) {
  const cached = await caches.match(request)
  if (cached) return cached
  const response = await fetch(request)
  if (response.ok) {
    const cache = await caches.open(SHELL)
    await cache.put(request, response.clone())
  }
  return response
}

const UNREACHABLE = [502, 503, 504]

async function data(request) {
  let response
  try {
    response = await fetch(request)
  } catch (error) {
    const cached = await caches.match(request, { cacheName: DATA })
    if (cached) return cached
    throw error
  }
  if (response.ok) {
    const cache = await caches.open(DATA)
    await cache.put(request, await stamped(response))
  } else if (UNREACHABLE.includes(response.status)) {
    const cached = await caches.match(request, { cacheName: DATA })
    if (cached) return cached
  }
  return response
}

self.addEventListener('fetch', (event) => {
  const request = event.request
  if (request.method !== 'GET') return
  const url = new URL(request.url)
  if (url.origin !== self.location.origin || !url.pathname.startsWith(BASE)) return
  const path = url.pathname.slice(BASE.length)
  if (request.mode === 'navigate') event.respondWith(navigate(request))
  else if (path.startsWith('assets/')) event.respondWith(asset(request))
  else if (KEPT_DATA.test(path)) event.respondWith(data(request))
})

function safePath(path) {
  if (typeof path !== 'string' || !path.startsWith('/') || path.startsWith('//') || path.includes('\\')) return '/'
  return path
}

const ACK = 'ack'

self.addEventListener('push', (event) => {
  if (!event.data) return
  const { title, body, path, tag, ack } = event.data.json()
  const token = typeof ack === 'string' && ack !== '' ? ack : null
  event.waitUntil(
    self.registration.showNotification(title, {
      body,
      tag,
      renotify: true,
      requireInteraction: true,
      icon: ICON,
      badge: ICON,
      actions: token ? [{ action: ACK, title: 'Acknowledge' }] : [],
      data: { path: safePath(path), ack: token },
    }),
  )
})

const inApp = (path) => `${BASE}${path.slice(1)}`

async function show(path) {
  const target = inApp(path)
  const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true })
  const same = windows.find((client) => {
    const url = new URL(client.url)
    return url.origin === self.location.origin && url.pathname.startsWith(BASE)
  })
  if (same) {
    const focused = await same.focus()
    return (focused ?? same).navigate(target)
  }
  return self.clients.openWindow(target)
}

async function acknowledged(token) {
  try {
    const response = await fetch(inApp('/api/pages/ack'), {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ token }),
      credentials: 'omit',
    })
    return response.ok
  } catch {
    return false
  }
}

async function acknowledge(notification) {
  const { path, ack } = notification.data ?? {}
  const done = await acknowledged(ack)
  return self.registration.showNotification(notification.title, {
    body: done ? 'Acknowledged.' : 'Could not acknowledge. Tap to open.',
    tag: notification.tag,
    silent: true,
    requireInteraction: !done,
    icon: ICON,
    badge: ICON,
    data: { path: safePath(path), ack: null },
  })
}

self.addEventListener('notificationclick', (event) => {
  event.notification.close()
  if (event.action === ACK && event.notification.data?.ack) event.waitUntil(acknowledge(event.notification))
  else event.waitUntil(show(safePath(event.notification.data?.path)))
})
