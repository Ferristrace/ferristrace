import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import type { LogPage, LogRecord } from '../src/data/logs'
import { load, stop } from './harness.ts'

type TailModule = typeof import('../src/data/tail')

const tail = await load<TailModule>('data/tail.ts')

after(stop)

const MS = 1_000_000

const line = (ms: number, body = `line at ${ms}`): LogRecord => ({
  time_ns: ms * MS,
  observed_ns: ms * MS,
  severity: 'info',
  service: 'checkout',
  body,
  trace_id: null,
  span_id: null,
  attributes: {},
  resource: {},
})

const times = (records: LogRecord[]) => records.map((record) => record.time_ns / MS)

describe('the live tail window', () => {
  it('reads the whole window before the first line is seen', () => {
    assert.deepEqual(tail.nextWindow(null, 60_000, 100_000), { from: 40_000, to: 100_000 })
  })

  it('reaches back past the newest line seen, to catch lines that arrive late', () => {
    assert.deepEqual(tail.nextWindow(90_000, 60_000, 100_000), { from: 90_000 - tail.LATE_MS, to: 100_000 })
  })

  it('never reaches back beyond the window the user chose', () => {
    assert.deepEqual(tail.nextWindow(10_000, 60_000, 100_000), { from: 40_000, to: 100_000 })
  })
})

describe('absorbing new lines', () => {
  it('puts lines that just arrived on top, newest first', () => {
    const was = tail.seeded([line(20), line(10)])
    assert.deepEqual(times(tail.absorbed(was, [line(40), line(30)], true).rows), [40, 30, 20, 10])
  })

  it('does not show a line twice when the overlap reads it again', () => {
    const was = tail.seeded([line(20), line(10)])
    assert.deepEqual(times(tail.absorbed(was, [line(30), line(20), line(10)], true).rows), [30, 20, 10])
  })

  it('keeps two identical lines when both are new', () => {
    const was = tail.seeded([line(10)])
    assert.deepEqual(times(tail.absorbed(was, [line(20, 'same'), line(20, 'same')], true).rows), [20, 20, 10])
  })

  it('slots a line that arrived late at its own time', () => {
    const was = tail.seeded([line(30), line(10)])
    assert.deepEqual(times(tail.absorbed(was, [line(30), line(20)], true).rows), [30, 20, 10])
  })

  it('keeps at most the newest lines the page can hold', () => {
    const full = tail.seeded(Array.from({ length: tail.KEPT }, (_, i) => line(10_000 - i)))
    const next = tail.absorbed(full, [line(20_000)], true)
    assert.equal(next.rows.length, tail.KEPT)
    assert.equal(next.rows[0].time_ns, 20_000 * MS)
  })

  it('ignores a line older than everything kept once the page is full', () => {
    const full = tail.seeded(Array.from({ length: tail.KEPT }, (_, i) => line(10_000 - i)))
    const paused = tail.paused(full)
    assert.equal(tail.absorbed(paused, [line(1)], true).waiting, 0)
  })

  it('says lines were skipped when one tick could not read them all', () => {
    const was = tail.seeded([line(10)])
    assert.equal(tail.absorbed(was, [line(20)], true).skipped, false)
    assert.equal(tail.absorbed(was, [line(20)], false).skipped, true)
  })
})

describe('pause and resume', () => {
  it('holds new lines while paused and counts them', () => {
    const was = tail.paused(tail.seeded([line(10)]))
    const next = tail.absorbed(was, [line(30), line(20)], true)
    assert.deepEqual(times(next.rows), [10])
    assert.equal(next.waiting, 2)
  })

  it('counts a held line once even when the overlap reads it again', () => {
    const was = tail.paused(tail.seeded([line(10)]))
    const once = tail.absorbed(was, [line(20)], true)
    assert.equal(tail.absorbed(once, [line(20)], true).waiting, 1)
  })

  it('shows the held lines on resume, in time order', () => {
    const was = tail.paused(tail.seeded([line(10)]))
    const next = tail.resumed(tail.absorbed(was, [line(30), line(20)], true))
    assert.deepEqual(times(next.rows), [30, 20, 10])
    assert.equal(next.waiting, 0)
    assert.equal(next.paused, false)
    assert.equal(next.held.length, 0)
  })
})

describe('reading one tick', () => {
  const pages = (...chunks: LogRecord[][]) => {
    const asked: (string | null)[] = []
    const page = async (before: string | null): Promise<LogPage> => {
      asked.push(before)
      const at = asked.length - 1
      return { records: chunks[at] ?? [], next: at < chunks.length - 1 ? `cursor-${at}` : null }
    }
    return { page, asked }
  }

  it('stops when the store has nothing older', async () => {
    const { page, asked } = pages([line(30), line(20)])
    assert.deepEqual(await tail.gathered(page, 10), { records: [line(30), line(20)], complete: true })
    assert.deepEqual(asked, [null])
  })

  it('stops once it reaches lines it has already seen', async () => {
    const { page, asked } = pages([line(30), line(5)], [line(4)])
    const got = await tail.gathered(page, 10)
    assert.equal(got.complete, true)
    assert.deepEqual(asked, [null])
  })

  it('follows the cursor and reports the tick incomplete when the page cap is hit first', async () => {
    const chunks = Array.from({ length: tail.PAGES + 1 }, (_, i) => [line(1000 - i)])
    const { page, asked } = pages(...chunks)
    const got = await tail.gathered(page, 10)
    assert.equal(got.complete, false)
    assert.equal(got.records.length, tail.PAGES)
    assert.deepEqual(asked, [null, 'cursor-0', 'cursor-1', 'cursor-2'])
  })
})
