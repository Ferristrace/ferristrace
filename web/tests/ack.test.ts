import { test } from 'node:test'
import assert from 'node:assert/strict'
import { ACK_PATH, WORDING, acknowledge, initialState, stateOf, tokenFrom } from '../src/pages/ack/ack.ts'

test('the token is read from the query and a missing one is invalid at once', () => {
  assert.equal(tokenFrom('?token=v1.abc.def'), 'v1.abc.def')
  assert.equal(tokenFrom('?token=%3Cb%3E%20x%26y'), '<b> x&y')
  assert.equal(tokenFrom('?token=%20%20'), null)
  assert.equal(tokenFrom('?token='), null)
  assert.equal(tokenFrom(''), null)
  assert.equal(initialState('v1.abc.def'), 'ready')
  assert.equal(initialState(null), 'invalid')
})

test('each answer of the server has its own state', () => {
  assert.equal(stateOf(204), 'acknowledged')
  assert.equal(stateOf(410), 'expired')
  assert.equal(stateOf(403), 'invalid')
  assert.equal(stateOf(404), 'invalid')
  assert.equal(stateOf(500), 'failed')
  assert.equal(stateOf(200), 'failed')
})

test('a click posts the token without cookies and reads the answer', async () => {
  const sent: { url: string; init: RequestInit }[] = []
  const answered = await acknowledge('v1.abc.def', async (url, init) => {
    sent.push({ url, init })
    return { status: 204 }
  })

  assert.equal(answered, 'acknowledged')
  assert.equal(sent.length, 1)
  assert.equal(sent[0].url, ACK_PATH)
  assert.equal(sent[0].init.method, 'POST')
  assert.equal(sent[0].init.credentials, 'omit')
  assert.deepEqual(JSON.parse(String(sent[0].init.body)), { token: 'v1.abc.def' })
})

test('a network error is its own state and an expired link is told apart', async () => {
  assert.equal(await acknowledge('v1.abc.def', async () => Promise.reject(new TypeError('offline'))), 'failed')
  assert.equal(await acknowledge('v1.abc.def', async () => ({ status: 410 })), 'expired')
})

test('every outcome shows different words', () => {
  const titles = (['acknowledged', 'expired', 'invalid', 'failed'] as const).map((state) => WORDING[state].title)
  assert.equal(new Set(titles).size, titles.length)
})
