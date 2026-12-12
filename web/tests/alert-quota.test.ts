import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import type { Rule } from '../src/data/alerts'
import { load, stop } from './harness.ts'

type Alerts = typeof import('../src/data/alerts')
type FormModule = typeof import('../src/pages/alerts/form')

const alerts = await load<Alerts>('data/alerts.ts')
const form = await load<FormModule>('pages/alerts/form.ts')

after(stop)

const rule = (): Rule => ({
  id: 'r1',
  name: 'quota',
  project: null,
  enabled: true,
  signal: { kind: 'quota' },
  condition: { op: '>=', threshold: 80 },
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

describe('a quota rule in the editor', () => {
  it('round-trips with no project', () => {
    const filled = form.formOf(rule())
    assert.equal(filled.kind, 'quota')
    assert.equal(filled.project, '')
    const built = form.definitionFrom(filled)
    assert.ok('definition' in built)
    assert.deepEqual(built.definition.signal, { kind: 'quota' })
    assert.deepEqual(built.definition.condition, { op: '>=', threshold: 80 })
    assert.equal(built.definition.project, null)
    assert.equal(built.definition.window_s, 300)
  })

  it('drops a project left in the form', () => {
    const built = form.definitionFrom({ ...form.formOf(rule()), project: 'p1' })
    assert.ok('definition' in built)
    assert.equal(built.definition.project, null)
  })

  it('sets >= 80 and clears the project when switching to it', () => {
    assert.deepEqual(form.kindChange('quota'), { kind: 'quota', op: '>=', threshold: '80', project: '' })
  })
})

describe('the summary of a quota rule', () => {
  it('reads the share used, the scope, the unit and the link', () => {
    assert.equal(alerts.conditionOf(rule()), 'monthly quota used >= 80 %')
    assert.equal(alerts.scopeOf(rule().signal), 'organisation')
    assert.equal(alerts.unitOf(rule().signal), '%')
    assert.deepEqual(alerts.signalLink(rule().signal), { to: '/settings/usage', label: 'Open usage' })
  })
})
