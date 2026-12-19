import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { Script, createContext } from 'node:vm'

type Shown = { title: string; options: Record<string, unknown> }
type Sent = { url: string; init: { method?: string; body?: string; credentials?: string } }

async function worker(answer: () => Promise<{ ok: boolean }>, script = 'https://app.example.com/sw.js') {
  const listeners = new Map<string, (event: unknown) => void>()
  const shown: Shown[] = []
  const sent: Sent[] = []
  const opened: string[] = []
  const self = {
    addEventListener: (type: string, listener: (event: unknown) => void) => listeners.set(type, listener),
    registration: {
      showNotification: async (title: string, options: Record<string, unknown>) => {
        shown.push({ title, options })
      },
    },
    clients: {
      matchAll: async () => [],
      openWindow: async (path: string) => {
        opened.push(path)
      },
    },
    location: new URL(script),
  }
  const fetch = (url: string, init: Sent['init']) => {
    sent.push({ url, init })
    return answer()
  }
  const source = await readFile(new URL('../public/sw.js', import.meta.url), 'utf8')
  new Script(source).runInContext(createContext({ self, fetch, URL, JSON }))
  const fire = async (type: string, event: Record<string, unknown>) => {
    let waited: Promise<unknown> = Promise.resolve()
    listeners.get(type)?.({ ...event, waitUntil: (promise: Promise<unknown>) => (waited = promise) })
    await waited
  }
  const push = (payload: Record<string, unknown>) => fire('push', { data: { json: () => payload } })
  const click = (notification: Shown, action = '') =>
    fire('notificationclick', {
      action,
      notification: { title: notification.title, tag: notification.options.tag, data: notification.options.data, close: () => {} },
    })
  return { shown, sent, opened, push, click }
}

const plain = (value: unknown) => (value === undefined ? undefined : JSON.parse(JSON.stringify(value)))

const page = { title: 'Checkout down', body: 'Paged. Tap to open.', path: '/incidents/9', tag: 'page-5' }

test('@spec-push-ack a page with a token offers Acknowledge, one without offers nothing', async () => {
  const phone = await worker(async () => ({ ok: true }))

  await phone.push({ ...page, ack: 'v1.abc.def' })
  await phone.push({ ...page, ack: null })

  assert.deepEqual(plain(phone.shown[0].options.actions), [{ action: 'ack', title: 'Acknowledge' }])
  assert.deepEqual(plain(phone.shown[1].options.actions), [])
})

test('@spec-push-ack Acknowledge posts the token without cookies and says it is done, without opening the app', async () => {
  const phone = await worker(async () => ({ ok: true }))
  await phone.push({ ...page, ack: 'v1.abc.def' })

  await phone.click(phone.shown[0], 'ack')

  assert.equal(phone.sent.length, 1)
  assert.equal(phone.sent[0].url, '/api/pages/ack')
  assert.equal(phone.sent[0].init.method, 'POST')
  assert.equal(phone.sent[0].init.credentials, 'omit')
  assert.deepEqual(JSON.parse(phone.sent[0].init.body ?? ''), { token: 'v1.abc.def' })
  assert.deepEqual(phone.opened, [])
  const after = phone.shown[1]
  assert.equal(after.title, 'Checkout down')
  assert.equal(after.options.body, 'Acknowledged.')
  assert.equal(after.options.tag, 'page-5')
  assert.equal(after.options.requireInteraction, false)
  assert.equal(after.options.actions, undefined)
})

test('@spec-push-ack a refused or unreachable acknowledgement says so and a tap still opens the page', async () => {
  for (const answer of [async () => ({ ok: false }), async () => Promise.reject(new Error('offline'))]) {
    const phone = await worker(answer)
    await phone.push({ ...page, ack: 'v1.abc.def' })

    await phone.click(phone.shown[0], 'ack')
    await phone.click(phone.shown[1])

    assert.equal(phone.shown[1].options.body, 'Could not acknowledge. Tap to open.')
    assert.equal(phone.shown[1].options.requireInteraction, true)
    assert.deepEqual(phone.opened, ['/incidents/9'])
  }
})

test('@spec-push-ack a tap on the notification itself opens the page and acknowledges nothing', async () => {
  const phone = await worker(async () => ({ ok: true }))
  await phone.push({ ...page, ack: 'v1.abc.def' })

  await phone.click(phone.shown[0])

  assert.deepEqual(phone.sent, [])
  assert.deepEqual(phone.opened, ['/incidents/9'])
})

test('@spec-worker-scope under a path prefix the worker acknowledges and opens pages under that prefix', async () => {
  const phone = await worker(async () => ({ ok: false }), 'https://app.example.com/observability/sw.js')
  await phone.push({ ...page, ack: 'v1.abc.def' })

  await phone.click(phone.shown[0], 'ack')
  await phone.click(phone.shown[1])

  assert.equal(phone.sent[0].url, '/observability/api/pages/ack')
  assert.deepEqual(phone.opened, ['/observability/incidents/9'])
})
