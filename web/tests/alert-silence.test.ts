import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import type { Rule } from '../src/data/alerts'
import { load, stop } from './harness.ts'

type Alerts = typeof import('../src/data/alerts')
type FormModule = typeof import('../src/pages/alerts/form')

const alerts = await load<Alerts>('data/alerts.ts')
const form = await load<FormModule>('pages/alerts/form.ts')

after(stop)

const rule = (service: string): Rule => ({
  id: 'r1',
  name: 'checkout is silent',
  project: null,
  enabled: true,
  signal: { kind: 'silence', service },
  condition: { op: '<', threshold: 1 },
  window_s: 600,
  pending_s: 0,
  severity: 'critical',
  no_data: 'no_data',
  channels: ['c1'],
  page: null,
  mentions: { roles: [], users: [] },
  state: { status: 'ok', value: 5, since_ms: 0, evaluated_ms: null, series: [] },
  silenced_until_ms: null,
})

describe('a silence rule in the editor', () => {
  it('goes from the rule to the form and back to the same signal body', () => {
    const filled = form.formOf(rule('checkout'))
    assert.equal(filled.kind, 'silence')
    assert.equal(filled.service, 'checkout')
    assert.equal(filled.op, '<')
    assert.equal(filled.threshold, '1')
    assert.equal(filled.windowMin, '10')
    const built = form.definitionFrom(filled)
    assert.ok('definition' in built)
    assert.deepEqual(built.definition.signal, { kind: 'silence', service: 'checkout' })
    assert.deepEqual(built.definition.condition, { op: '<', threshold: 1 })
    assert.equal(built.definition.window_s, 600)
  })

  it('sets < 1 over 10 min when switching to it, and leaves other kinds alone', () => {
    assert.deepEqual(form.kindChange('silence'), { kind: 'silence', op: '<', threshold: '1', windowMin: '10' })
    assert.deepEqual(form.kindChange('logs'), { kind: 'logs' })
  })

  it('is a problem without a service', () => {
    const blank = { ...form.BLANK, name: 'n', ...form.kindChange('silence') }
    assert.deepEqual(form.definitionFrom(blank), { problem: 'Choose a service' })
    assert.deepEqual(form.definitionFrom({ ...blank, service: '  ' }), { problem: 'Choose a service' })
    assert.ok('definition' in form.definitionFrom({ ...blank, service: 'checkout' }))
  })
})

describe('the summary of a silence rule', () => {
  it('reads the service, the items and the window', () => {
    assert.equal(alerts.conditionOf(rule('checkout')), 'checkout sent < 1 items over 10 min')
    assert.equal(alerts.scopeOf(rule('checkout').signal), 'service = checkout')
    assert.equal(alerts.unitOf(rule('checkout').signal), 'items')
  })
})
