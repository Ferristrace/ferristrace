import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import type { SpanStatus } from '../src/data/traces'
import { createElement, html, load, stop } from './harness.ts'

type Traces = typeof import('../src/data/traces')
type Badges = typeof import('../src/components/ft/SpanStatusBadge')

const traces = await load<Traces>('data/traces.ts')
const badges = await load<Badges>('components/ft/SpanStatusBadge.tsx')

after(stop)

const span = (status: SpanStatus, parent: string | null = null) => ({ status, parent_span_id: parent })

describe('the status of a trace', () => {
  it('is error as soon as one span failed', () => {
    assert.equal(traces.traceStatus([span('ok'), span('error', 'a')]), 'error')
  })

  it('is the status of the root otherwise, wherever the root is in the list', () => {
    assert.equal(traces.traceStatus([span('ok'), span('unset', 'a')]), 'ok')
    assert.equal(traces.traceStatus([span('ok', 'a'), span('unset')]), 'unset')
  })

  it('is the status of the first span when the root is missing', () => {
    assert.equal(traces.traceStatus([span('ok', 'a'), span('unset', 'a')]), 'ok')
  })

  it('shows unset in a neutral badge, not as OK', () => {
    const shown = html(createElement(badges.SpanStatusBadge, { status: 'unset' }))
    assert.match(shown, />UNSET</)
    assert.doesNotMatch(shown, /success/)
  })
})
