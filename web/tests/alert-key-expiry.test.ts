import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import type { Rule } from '../src/data/alerts'
import { load, stop } from './harness.ts'

type Alerts = typeof import('../src/data/alerts')
type FormModule = typeof import('../src/pages/alerts/form')

const alerts = await load<Alerts>('data/alerts.ts')
const form = await load<FormModule>('pages/alerts/form.ts')

after(stop)

const rule = (project: string | null = null): Rule => ({
  id: 'r1',
  name: 'keys',
  project,
  enabled: true,
  signal: { kind: 'key_expiry' },
  condition: { op: '<=', threshold: 7 },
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

describe('a key expiry rule in the editor', () => {
  it('round-trips with no project', () => {
    const filled = form.formOf(rule())
    assert.equal(filled.kind, 'key_expiry')
    const built = form.definitionFrom(filled)
    assert.ok('definition' in built)
    assert.deepEqual(built.definition.signal, { kind: 'key_expiry' })
    assert.deepEqual(built.definition.condition, { op: '<=', threshold: 7 })
    assert.equal(built.definition.project, null)
    assert.equal(built.definition.window_s, 300)
  })

  it('keeps the project of the rule', () => {
    const filled = form.formOf(rule('p1'))
    assert.equal(filled.project, 'p1')
    const built = form.definitionFrom(filled)
    assert.ok('definition' in built)
    assert.equal(built.definition.project, 'p1')
  })

  it('sets <= 7 when switching to it and leaves the project alone', () => {
    assert.deepEqual(form.kindChange('key_expiry'), { kind: 'key_expiry', op: '<=', threshold: '7' })
  })
})

describe('the summary of a key expiry rule', () => {
  it('reads the days, the scope, the unit and the link', () => {
    assert.equal(alerts.conditionOf(rule()), 'days to the soonest key expiry <= 7 days')
    assert.equal(alerts.scopeOf(rule().signal), 'every key')
    assert.equal(alerts.scopeOf(rule('p1').signal, 'p1'), 'keys of the project')
    assert.equal(alerts.unitOf(rule().signal), 'days')
    assert.deepEqual(alerts.signalLink(rule().signal), { to: '/settings/project/api-keys', label: 'Open api keys' })
  })
})
