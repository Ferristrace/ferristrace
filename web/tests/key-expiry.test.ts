import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import { load, stop } from './harness.ts'

type Keys = typeof import('../src/data/keys')

const keys = await load<Keys>('data/keys.ts')

after(stop)

describe('the expiry of an api key', () => {
  it('ends at the last millisecond of the chosen day in local time', () => {
    assert.equal(keys.expiryEndOfDay('2030-03-04'), new Date(2030, 2, 4, 23, 59, 59, 999).getTime())
  })

  it('reads an empty or impossible date as none', () => {
    assert.equal(keys.expiryEndOfDay(''), null)
    assert.equal(keys.expiryEndOfDay('2030-02-31'), null)
    assert.equal(keys.expiryEndOfDay('soon'), null)
  })

  it('refuses a day already over', () => {
    const now = new Date(2030, 2, 4, 12).getTime()
    assert.equal(keys.expiryProblem('', now), null)
    assert.equal(keys.expiryProblem('2030-03-04', now), null)
    assert.equal(keys.expiryProblem('2030-03-03', now), 'the expiry must be in the future')
    assert.equal(keys.expiryProblem('2030-02-31', now), 'the expiry is not a valid date')
  })

  it('marks a key expired only once its instant has passed', () => {
    assert.equal(keys.keyExpired({ expires_at_ms: null }, 10), false)
    assert.equal(keys.keyExpired({ expires_at_ms: 11 }, 10), false)
    assert.equal(keys.keyExpired({ expires_at_ms: 10 }, 10), true)
  })
})
