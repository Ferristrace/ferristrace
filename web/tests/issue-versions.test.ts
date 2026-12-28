import { test } from 'node:test'
import assert from 'node:assert/strict'
import { regressedLabel } from '../src/lib/regression.ts'

test('a regression names its release when it is known', () => {
  assert.equal(regressedLabel({ regressed: true, regressed_in: '2.1.0' }), 'Regressed in 2.1.0')
  assert.equal(regressedLabel({ regressed: true, regressed_in: null }), 'Regressed')
  assert.equal(regressedLabel({ regressed: false, regressed_in: null }), null)
})
