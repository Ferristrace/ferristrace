import assert from 'node:assert/strict'
import { after, describe, test } from 'node:test'
import { ErrorResponse, ErrorTimeout } from 'oidc-client-ts'
import { load, stop } from './harness.ts'

const { isRefusal, retryDelay, isOutdated, sessionState } = await load('auth/renewal.ts')
const { ApiError, isUnauthorized, replayOutdated } = await load('auth/client.ts')

after(stop)

describe('isRefusal', () => {
  for (const error of ['invalid_grant', 'invalid_client']) {
    test(`should end the session when the provider answers ${error}`, () => {
      assert.equal(isRefusal(new ErrorResponse({ error })), true)
    })
  }

  for (const error of ['temporarily_unavailable', 'server_error', 'Internal Server Error']) {
    test(`should keep the session when the provider answers ${error}`, () => {
      assert.equal(isRefusal(new ErrorResponse({ error })), false)
    })
  }

  test('should keep the session when the provider does not answer in time', () => {
    assert.equal(isRefusal(new ErrorTimeout('Network timed out')), false)
  })

  test('should keep the session when the network is down', () => {
    assert.equal(isRefusal(new TypeError('Failed to fetch')), false)
  })
})

describe('retryDelay', () => {
  test('should double from one second up to thirty when renewals keep failing', () => {
    const delays = [1, 2, 3, 4, 5, 6, 60].map(retryDelay)
    assert.deepEqual(delays, [1_000, 2_000, 4_000, 8_000, 16_000, 30_000, 30_000])
  })
})

describe('isOutdated', () => {
  test('should be true when the token sent has expired', () => {
    assert.equal(isOutdated('old', { access_token: 'old', refresh_token: 'r', expired: true }), true)
  })

  test('should be true when the token sent was replaced since', () => {
    assert.equal(isOutdated('old', { access_token: 'new', refresh_token: 'r', expired: false }), true)
  })

  test('should be false when the token sent is the current one', () => {
    assert.equal(isOutdated('new', { access_token: 'new', refresh_token: 'r', expired: false }), false)
  })

  test('should be false when there is no refresh token', () => {
    assert.equal(isOutdated('old', { access_token: 'old', expired: true }), false)
  })

  test('should be false when nobody is signed in', () => {
    assert.equal(isOutdated('old', null), false)
  })
})

describe('sessionState', () => {
  const expired = { loading: false, authenticated: false, renewable: true, signedOut: false, open: false }

  test('should renew rather than sign in again when the page opens on an expired token', () => {
    assert.equal(sessionState(expired), 'renewing')
  })

  test('should be absent when the expired token cannot be renewed', () => {
    assert.equal(sessionState({ ...expired, renewable: false }), 'absent')
  })

  test('should be absent when the person signed out in this tab', () => {
    assert.equal(sessionState({ ...expired, signedOut: true }), 'absent')
  })

  test('should be ready when a public page opens without a session', () => {
    assert.equal(sessionState({ ...expired, renewable: false, open: true }), 'ready')
  })

  test('should be ready when the token is valid', () => {
    assert.equal(sessionState({ ...expired, authenticated: true }), 'ready')
  })

  test('should wait when the stored session is still being read', () => {
    assert.equal(sessionState({ ...expired, loading: true }), 'loading')
  })
})

describe('isUnauthorized', () => {
  test('should be true when a current token is answered 401', () => {
    assert.equal(isUnauthorized(new ApiError(401, '')), true)
  })

  test('should be false when an outdated token is answered 401', () => {
    assert.equal(isUnauthorized(new ApiError(401, '', true)), false)
  })
})

describe('replayOutdated', () => {
  test('should replay a mutation once when its token was outdated', () => {
    assert.equal(replayOutdated(0, new ApiError(401, '', true)), true)
  })

  test('should not replay it a second time', () => {
    assert.equal(replayOutdated(1, new ApiError(401, '', true)), false)
  })

  test('should not replay a mutation refused for another reason', () => {
    assert.equal(replayOutdated(0, new ApiError(401, '')), false)
    assert.equal(replayOutdated(0, new ApiError(500, '')), false)
    assert.equal(replayOutdated(0, new TypeError('Failed to fetch')), false)
  })
})
