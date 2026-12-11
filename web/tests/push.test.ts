import { test } from 'node:test'
import assert from 'node:assert/strict'
import { isIos, keyBytes, notificationPath, pushState, sameKey, type PushInputs } from '../src/lib/push.ts'

const ready: PushInputs = { supported: true, ios: false, standalone: false, publicKey: 'key', permission: 'default', subscribed: false }

test('@spec-push-state a ready browser is off until it subscribes, then on', () => {
  assert.equal(pushState(ready), 'off')
  assert.equal(pushState({ ...ready, permission: 'granted', subscribed: true }), 'on')
})

test('@spec-push-state an unsupported browser beats every state but the iOS hint', () => {
  assert.equal(pushState({ ...ready, supported: false, publicKey: null, permission: 'denied', subscribed: true }), 'unsupported')
  assert.equal(pushState({ ...ready, supported: false, ios: true, standalone: true }), 'unsupported')
})

test('@spec-push-state an iOS browser outside the home screen app is told to install it', () => {
  assert.equal(pushState({ ...ready, supported: false, ios: true, publicKey: null, permission: 'denied' }), 'ios-not-installed')
  assert.equal(pushState({ ...ready, ios: true, standalone: true }), 'off')
})

test('@spec-push-key a subscription matches only the key it was made with', () => {
  assert.equal(sameKey(keyBytes('AQID').buffer, 'AQID'), true)
  assert.equal(sameKey(keyBytes('AQIE').buffer, 'AQID'), false)
  assert.equal(sameKey(null, 'AQID'), false)
  assert.equal(sameKey(keyBytes('AQID').buffer, null), false)
})

test('@spec-push-state a server without push config comes before a blocked permission', () => {
  assert.equal(pushState({ ...ready, publicKey: null, permission: 'denied' }), 'not-configured')
})

test('@spec-push-state a denied permission is blocked even with a subscription', () => {
  assert.equal(pushState({ ...ready, permission: 'denied', subscribed: true }), 'blocked')
})

test('@spec-push-key padded and unpadded base64url decode to the same bytes', () => {
  assert.deepEqual([...keyBytes('AQID')], [1, 2, 3])
  assert.deepEqual([...keyBytes('AQI')], [1, 2])
  assert.deepEqual([...keyBytes('AQI=')], [1, 2])
  assert.deepEqual([...keyBytes('-_8')], [251, 255])
})

test('@spec-push-click only same-origin relative paths are followed', () => {
  assert.equal(notificationPath('/oncall/pages?x=1'), '/oncall/pages?x=1')
  assert.equal(notificationPath('https://evil.example/'), '/')
  assert.equal(notificationPath('//evil.example'), '/')
  assert.equal(notificationPath('/\\evil.example'), '/')
  assert.equal(notificationPath('oncall'), '/')
  assert.equal(notificationPath(undefined), '/')
})

test('@spec-push-ios iPadOS is spotted by its touch points', () => {
  assert.equal(isIos('iPhone', 5, 'Mozilla iPhone'), true)
  assert.equal(isIos('MacIntel', 5, 'Mozilla Macintosh'), true)
  assert.equal(isIos('MacIntel', 0, 'Mozilla Macintosh'), false)
})

test('@spec-push-worker the service worker compiles', async () => {
  const { readFile } = await import('node:fs/promises')
  const { Script } = await import('node:vm')
  const source = await readFile(new URL('../public/sw.js', import.meta.url), 'utf8')
  assert.doesNotThrow(() => new Script(source))
})
