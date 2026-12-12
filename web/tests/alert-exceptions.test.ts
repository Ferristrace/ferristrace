import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import type { Rule } from '../src/data/alerts'
import { load, stop } from './harness.ts'

type Alerts = typeof import('../src/data/alerts')
type FormModule = typeof import('../src/pages/alerts/form')

const alerts = await load<Alerts>('data/alerts.ts')
const form = await load<FormModule>('pages/alerts/form.ts')

after(stop)

const rule = (service: string | null): Rule => ({
  id: 'r1',
  name: 'new exception',
  project: null,
  enabled: true,
  signal: { kind: 'exceptions', service },
  condition: { op: '>', threshold: 0 },
  window_s: 300,
  pending_s: 0,
  severity: 'warning',
  no_data: 'ok',
  channels: ['c1'],
  page: null,
  mentions: { roles: [], users: [] },
  state: { status: 'ok', value: 0, since_ms: 0, evaluated_ms: null, series: [] },
  silenced_until_ms: null,
})

describe('a new exception rule in the editor', () => {
  it('round-trips with a service', () => {
    const filled = form.formOf(rule('checkout'))
    assert.equal(filled.kind, 'exceptions')
    assert.equal(filled.service, 'checkout')
    const built = form.definitionFrom(filled)
    assert.ok('definition' in built)
    assert.deepEqual(built.definition.signal, { kind: 'exceptions', service: 'checkout' })
    assert.deepEqual(built.definition.condition, { op: '>', threshold: 0 })
    assert.equal(built.definition.window_s, 300)
  })

  it('round-trips without a service, and an empty service is null', () => {
    const filled = form.formOf(rule(null))
    assert.equal(filled.service, '')
    const built = form.definitionFrom(filled)
    assert.ok('definition' in built)
    assert.deepEqual(built.definition.signal, { kind: 'exceptions', service: null })
    const blank = form.definitionFrom({ ...filled, service: '  ' })
    assert.ok('definition' in blank)
    assert.deepEqual(blank.definition.signal, { kind: 'exceptions', service: null })
  })

  it('sets > 0 over 5 min when switching to it', () => {
    assert.deepEqual(form.kindChange('exceptions'), { kind: 'exceptions', op: '>', threshold: '0', windowMin: '5' })
  })
})

describe('the summary of a new exception rule', () => {
  it('reads the groups, the scope, the unit and the link', () => {
    assert.equal(alerts.conditionOf(rule('checkout')), 'new exception groups > 0 over 5 min')
    assert.equal(alerts.scopeOf(rule('checkout').signal), 'service = checkout')
    assert.equal(alerts.scopeOf(rule(null).signal), 'any service')
    assert.equal(alerts.unitOf(rule(null).signal), 'groups')
    assert.deepEqual(alerts.signalLink(rule('checkout').signal), { to: '/issues', label: 'Open issues' })
  })
})
