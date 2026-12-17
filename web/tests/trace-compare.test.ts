import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import type { Span, TraceRow } from '../src/data/traces'
import { load, stop } from './harness.ts'

type Diff = typeof import('../src/data/traceDiff')

const diff = await load<Diff>('data/traceDiff.ts')

after(stop)

const span = (id: string, name: string, durationMs: number, parent: string | null = null, startMs = 0, svc = 'checkout'): Span => ({
  id,
  parent,
  name,
  svc,
  depth: 0,
  startUs: startMs * 1000,
  durationUs: durationMs * 1000,
  offset: 0,
  width: 0,
  dur: '',
  status: 'ok',
  err: false,
  kind: 'SERVER',
  attrs: [],
  events: [],
})

const row = (id: string, durationMs: number, extra: Partial<TraceRow> = {}): TraceRow => ({
  id,
  root: 'GET /cart',
  svc: 'checkout',
  status: 'ok',
  code: 200,
  start: '',
  startedAtMs: 0,
  durationMs,
  dur: '',
  spans: 1,
  errors: 0,
  ...extra,
})

const shape = (rows: ReturnType<typeof diff.compared>) => rows.map((r) => `${'  '.repeat(r.depth)}${r.name} ${r.change}`)

describe('comparing two traces of one endpoint', () => {
  it('pairs spans by their place in the tree, not by their id', () => {
    const slow = [span('s1', 'GET /cart', 900), span('s2', 'SELECT cart', 800, 's1')]
    const base = [span('b1', 'GET /cart', 100), span('b2', 'SELECT cart', 50, 'b1')]
    assert.deepEqual(shape(diff.compared(slow, base)), ['GET /cart slower', '  SELECT cart slower'])
  })

  it('marks a span only the slow trace has as appeared', () => {
    const slow = [span('s1', 'GET /cart', 300), span('s2', 'SELECT cart', 20, 's1'), span('s3', 'retry payment', 200, 's1', 30)]
    const base = [span('b1', 'GET /cart', 100), span('b2', 'SELECT cart', 20, 'b1')]
    assert.deepEqual(shape(diff.compared(slow, base)), ['GET /cart slower', '  SELECT cart same', '  retry payment appeared'])
  })

  it('marks a span only the normal trace has as disappeared, with its children', () => {
    const slow = [span('s1', 'GET /cart', 300)]
    const base = [span('b1', 'GET /cart', 280), span('b2', 'cache get', 5, 'b1'), span('b3', 'redis GET', 4, 'b2')]
    assert.deepEqual(shape(diff.compared(slow, base)), ['GET /cart same', '  cache get disappeared', '    redis GET disappeared'])
  })

  it('pairs repeated calls in start order, so extra calls show as appeared', () => {
    const slow = [span('s1', 'GET /cart', 50), span('s2', 'SELECT item', 2, 's1', 1), span('s3', 'SELECT item', 2, 's1', 4), span('s4', 'SELECT item', 2, 's1', 7)]
    const base = [span('b1', 'GET /cart', 45), span('b2', 'SELECT item', 2, 'b1', 1)]
    assert.deepEqual(shape(diff.compared(slow, base)), ['GET /cart same', '  SELECT item same', '  SELECT item appeared', '  SELECT item appeared'])
  })

  it('does not pair spans of the same name from different services', () => {
    const slow = [span('s1', 'GET /cart', 50), span('s2', 'call', 5, 's1', 0, 'pricing')]
    const base = [span('b1', 'GET /cart', 50), span('b2', 'call', 5, 'b1', 0, 'stock')]
    assert.deepEqual(shape(diff.compared(slow, base)), ['GET /cart same', '  call appeared', '  call disappeared'])
  })

  it('counts each kind of change', () => {
    const slow = [span('s1', 'GET /cart', 300), span('s3', 'retry', 200, 's1')]
    const base = [span('b1', 'GET /cart', 100), span('b2', 'cache get', 5, 'b1')]
    assert.deepEqual(diff.tallied(diff.compared(slow, base)), { slower: 1, faster: 0, same: 0, appeared: 1, disappeared: 1 })
  })
})

describe('what counts as a change', () => {
  it('ignores a gap under a millisecond', () => {
    assert.equal(diff.changeOf(900, 100), 'same')
  })

  it('ignores a gap under a fifth of the normal duration', () => {
    assert.equal(diff.changeOf(115_000, 100_000), 'same')
  })

  it('calls a clear gap slower or faster', () => {
    assert.equal(diff.changeOf(200_000, 100_000), 'slower')
    assert.equal(diff.changeOf(50_000, 100_000), 'faster')
  })
})

describe('picking a normal trace', () => {
  it('takes the median duration of the same endpoint', () => {
    const rows = [row('a', 10), row('b', 30), row('c', 20), row('slow', 900)]
    assert.equal(diff.typical(rows, rows[3])?.id, 'c')
  })

  it('leaves out failed traces and other endpoints', () => {
    const rows = [row('a', 10, { status: 'error' }), row('b', 30, { root: 'GET /home' }), row('c', 20, { svc: 'web' }), row('d', 40), row('slow', 900)]
    assert.equal(diff.typical(rows, rows[4])?.id, 'd')
  })

  it('finds nothing when the slow trace is the only one', () => {
    assert.equal(diff.typical([row('slow', 900)], row('slow', 900)), null)
  })
})
