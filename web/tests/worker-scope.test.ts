import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { Script, createContext } from 'node:vm'

async function worker(script: string, held: string[] = []) {
  const listeners = new Map<string, (event: unknown) => void>()
  const deleted: string[] = []
  const self = {
    addEventListener: (type: string, listener: (event: unknown) => void) => listeners.set(type, listener),
    location: new URL(script),
    clients: { claim: async () => undefined },
  }
  const caches = {
    match: async () => undefined,
    keys: async () => held,
    delete: async (name: string) => {
      deleted.push(name)
      return true
    },
  }
  const source = await readFile(new URL('../public/sw.js', import.meta.url), 'utf8')
  new Script(source).runInContext(createContext({ self, caches, fetch: () => new Promise(() => undefined), URL, JSON }))
  const activate = async () => {
    let waited: Promise<unknown> = Promise.resolve()
    listeners.get('activate')?.({ waitUntil: (promise: Promise<unknown>) => (waited = promise) })
    await waited
  }
  const answers = (url: string, mode = 'cors') => {
    let answered = false
    listeners.get('fetch')?.({
      request: { method: 'GET', url, mode },
      respondWith: () => {
        answered = true
      },
    })
    return answered
  }
  return { deleted, activate, answers }
}

test('@spec-worker-scope the worker answers only for the paths under its own prefix', async () => {
  const app = await worker('https://h.example/observability/sw.js')

  assert.equal(app.answers('https://h.example/observability/traces', 'navigate'), true)
  assert.equal(app.answers('https://h.example/observability/assets/app.js'), true)
  assert.equal(app.answers('https://h.example/observability/api/orgs/o/incidents'), true)
  assert.equal(app.answers('https://h.example/realms/master/account', 'navigate'), false)
  assert.equal(app.answers('https://h.example/assets/app.js'), false)
  assert.equal(app.answers('https://h.example/api/orgs/o/incidents'), false)
})

test('@spec-worker-scope at the root the worker still answers for the app', async () => {
  const app = await worker('https://h.example/sw.js')

  assert.equal(app.answers('https://h.example/traces', 'navigate'), true)
  assert.equal(app.answers('https://h.example/assets/app.js'), true)
  assert.equal(app.answers('https://h.example/auth/me'), true)
  assert.equal(app.answers('https://h.example/api/orgs/o/logs'), false)
})

test('@spec-worker-scope activation clears only the stale caches of FerrisTrace', async () => {
  const app = await worker('https://h.example/observability/sw.js', ['ferristrace-shell-v2', 'ferristrace-shell-v3', 'ferristrace-data-v1', 'ferriskey-assets'])

  await app.activate()

  assert.deepEqual(app.deleted, ['ferristrace-shell-v2'])
})

test('@spec-worker-scope the offline page needs no other file', async () => {
  const page = await readFile(new URL('../public/offline.html', import.meta.url), 'utf8')
  const loaded = [...page.matchAll(/\b(?:src|href)="([^"]*)"/g)].map(([, target]) => target)

  assert.equal(loaded.length, 1)
  assert.match(loaded[0], /^data:image\/png;base64,/)
  assert.doesNotMatch(page, /url\(/)
})
