import assert from 'node:assert/strict'
import { after, beforeEach, describe, test } from 'node:test'
import { ErrorResponse, ErrorTimeout, User } from 'oidc-client-ts'
import { load, stop } from './harness.ts'

function memory(): Storage {
  const held = new Map<string, string>()
  return {
    getItem: (key) => held.get(key) ?? null,
    setItem: (key, value) => void held.set(key, String(value)),
    removeItem: (key) => void held.delete(key),
    clear: () => held.clear(),
    key: (at) => [...held.keys()][at] ?? null,
    get length() {
      return held.size
    },
  }
}

const page = Object.assign(new EventTarget(), {
  location: { origin: 'https://app.test', pathname: '/traces', search: '', hash: '' },
  localStorage: memory(),
  sessionStorage: memory(),
})
Object.assign(globalThis, { window: page })

type Oidc = typeof import('../src/auth/oidc')
const oidc = await load<Oidc>('auth/oidc.ts')

after(stop)

const inSeconds = (seconds: number) => Math.floor(Date.now() / 1000) + seconds

const held = (access_token: string, expires_at: number) =>
  new User({ access_token, refresh_token: 'refresh', token_type: 'Bearer', profile: { sub: 'someone', iss: '', aud: '', exp: 0, iat: 0 }, expires_at })

const provider = oidc.createUserManager('https://auth.test/realms/ferristrace', 'console')

let stored: User | null = null
let renewals = 0
let redirects = 0
let answer: () => Promise<User> = async () => held('fresh', inSeconds(300))

Object.assign(provider, {
  getUser: async () => stored,
  removeUser: async () => {
    stored = null
  },
  signinSilent: async () => {
    renewals += 1
    stored = await answer()
    return stored
  },
  signinRedirect: async () => {
    redirects += 1
  },
})

const settled = () => new Promise((resolve) => setTimeout(resolve, 0))

beforeEach(() => {
  page.sessionStorage.clear()
  stored = held('stale', inSeconds(-10))
  renewals = 0
  redirects = 0
})

test('the provider sends the person back to the root of the app', () => {
  assert.equal(provider.settings.redirect_uri, 'https://app.test/')
  assert.equal(provider.settings.post_logout_redirect_uri, 'https://app.test/')
})

describe('reading the access token of an expired session', () => {
  test('should renew it with the refresh token and send the new one', async () => {
    answer = async () => held('fresh', inSeconds(300))
    assert.equal(await oidc.accessToken(), 'fresh')
    await settled()
    assert.equal(redirects, 0)
  })

  test('should not renew a token that is not due', async () => {
    stored = held('current', inSeconds(300))
    assert.equal(await oidc.accessToken(), 'current')
    assert.equal(renewals, 0)
  })

  test('should send the person to FerrisKey when it refuses the refresh token', async () => {
    answer = async () => {
      throw new ErrorResponse({ error: 'invalid_grant' })
    }
    assert.equal(await oidc.accessToken(), 'stale')
    await settled()
    assert.equal(redirects, 1)
    assert.equal(stored, null)
  })

  test('should keep the session and wait before retrying when FerrisKey does not answer', async () => {
    answer = async () => {
      throw new ErrorTimeout('Network timed out')
    }
    let told = 0
    page.addEventListener(oidc.UNREACHABLE, () => {
      told += 1
    })
    assert.equal(await oidc.accessToken(), 'stale')
    assert.equal(await oidc.accessToken(), 'stale')
    await settled()
    assert.equal(renewals, 1)
    assert.equal(told, 1)
    assert.equal(redirects, 0)
    assert.notEqual(stored, null)
  })
})
