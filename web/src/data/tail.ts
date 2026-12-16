import { useEffect, useReducer } from 'react'
import { json, post } from '@/auth/client'
import { useOrganisations } from '@/auth/session'
import { msOf, searchBody, type LogPage, type LogRecord } from '@/data/logs'
import type { Placement } from '@/data/placement'
import { useScope } from '@/lib/scope'
import type { Node } from '@/lib/queryLang'

export const TAIL_MS = 2000
export const LATE_MS = 10_000
export const KEPT = 1000
export const SEED = 100
export const PAGE = 500
export const PAGES = 4

export type Tail = {
  rows: LogRecord[]
  held: LogRecord[]
  waiting: number
  paused: boolean
  skipped: boolean
}

export const IDLE: Tail = { rows: [], held: [], waiting: 0, paused: false, skipped: false }

export const keyOf = (record: LogRecord) => `${record.time_ns}:${record.observed_ns}:${record.span_id ?? ''}:${record.body}`

function merged(a: LogRecord[], b: LogRecord[]): LogRecord[] {
  const out: LogRecord[] = []
  let i = 0
  let j = 0
  while (out.length < KEPT && (i < a.length || j < b.length)) {
    if (j >= b.length || (i < a.length && a[i].time_ns >= b[j].time_ns)) out.push(a[i++])
    else out.push(b[j++])
  }
  return out
}

export function nextWindow(since: number | null, rangeMs: number, now: number): { from: number; to: number } {
  if (since === null) return { from: now - rangeMs, to: now }
  return { from: Math.max(now - rangeMs, since - LATE_MS), to: Math.max(now, since + 1) }
}

export const seeded = (records: LogRecord[]): Tail => ({ ...IDLE, rows: records.slice(0, KEPT) })

export function absorbed(tail: Tail, fetched: LogRecord[], complete: boolean): Tail {
  const seen = new Map<string, number>()
  for (const record of [...tail.held, ...tail.rows]) {
    const key = keyOf(record)
    seen.set(key, (seen.get(key) ?? 0) + 1)
  }
  const kept = merged(tail.held, tail.rows)
  const oldest = kept.length >= KEPT ? kept[KEPT - 1].time_ns : -Infinity
  const fresh = fetched
    .filter((record) => {
      const key = keyOf(record)
      const left = seen.get(key) ?? 0
      if (left > 0) {
        seen.set(key, left - 1)
        return false
      }
      return record.time_ns > oldest
    })
    .sort((a, b) => b.time_ns - a.time_ns)
  const skipped = tail.skipped || !complete
  if (tail.paused) return { ...tail, held: merged(fresh, tail.held), waiting: tail.waiting + fresh.length, skipped }
  return { ...tail, rows: merged(fresh, tail.rows), skipped }
}

export const paused = (tail: Tail): Tail => (tail.paused ? tail : { ...tail, paused: true })

export const resumed = (tail: Tail): Tail => ({ ...tail, paused: false, rows: merged(tail.held, tail.rows), held: [], waiting: 0 })

export async function gathered(page: (before: string | null) => Promise<LogPage>, sinceMs: number): Promise<{ records: LogRecord[]; complete: boolean }> {
  const records: LogRecord[] = []
  let before: string | null = null
  for (let n = 0; n < PAGES; n++) {
    const got: LogPage = await page(before)
    records.push(...got.records)
    before = got.next
    const last = got.records[got.records.length - 1]
    if (before === null || (last !== undefined && msOf(last.time_ns) < sinceMs)) return { records, complete: true }
  }
  return { records, complete: false }
}

type State = { tail: Tail; pending: boolean; failed: unknown }

type Action =
  | { kind: 'reset' }
  | { kind: 'seed'; records: LogRecord[] }
  | { kind: 'absorb'; records: LogRecord[]; complete: boolean }
  | { kind: 'pause' }
  | { kind: 'resume' }
  | { kind: 'failed'; error: unknown }

const START: State = { tail: IDLE, pending: true, failed: null }

function reduce(state: State, action: Action): State {
  switch (action.kind) {
    case 'reset': return START
    case 'seed': return { tail: { ...seeded(action.records), paused: state.tail.paused }, pending: false, failed: null }
    case 'absorb': return { tail: absorbed(state.tail, action.records, action.complete), pending: false, failed: null }
    case 'pause': return { ...state, tail: paused(state.tail) }
    case 'resume': return { ...state, tail: resumed(state.tail) }
    case 'failed': return { ...state, pending: false, failed: action.error }
  }
}

export function useLogTail(items: Node[], rangeMs: number, placement: Placement, on: boolean) {
  const { active } = useOrganisations()
  const { project } = useScope()
  const [state, dispatch] = useReducer(reduce, START)
  const org = active?.org
  const itemsKey = JSON.stringify(items)
  const placementKey = JSON.stringify(placement)

  useEffect(() => {
    if (!on || !org) return
    let stopped = false
    let timer: ReturnType<typeof setTimeout> | undefined
    let since: number | null = null
    dispatch({ kind: 'reset' })
    const run = async () => {
      if (stopped) return
      if (typeof document !== 'undefined' && document.hidden) {
        timer = setTimeout(run, TAIL_MS)
        return
      }
      const bounds = nextWindow(since, rangeMs, Date.now())
      const ask = async (before: string | null, limit: number) => {
        const body = searchBody(items, bounds, project, placement)
        body.limit = limit
        if (before) body.before = before
        return json<LogPage>(await post(`/api/orgs/${org}/logs/search`, body))
      }
      try {
        if (since === null) {
          const page = await ask(null, SEED)
          if (stopped) return
          dispatch({ kind: 'seed', records: page.records })
          since = page.records[0] ? msOf(page.records[0].time_ns) : bounds.to
        } else {
          const got = await gathered((before) => ask(before, PAGE), since)
          if (stopped) return
          dispatch({ kind: 'absorb', ...got })
          if (got.records[0]) since = Math.max(since, msOf(got.records[0].time_ns))
        }
      } catch (error) {
        if (stopped) return
        dispatch({ kind: 'failed', error })
      }
      timer = setTimeout(run, TAIL_MS)
    }
    void run()
    return () => {
      stopped = true
      clearTimeout(timer)
    }
  }, [on, org, project, rangeMs, itemsKey, placementKey])

  return {
    ...state.tail,
    pending: state.pending,
    failed: state.failed,
    pause: () => dispatch({ kind: 'pause' }),
    resume: () => dispatch({ kind: 'resume' }),
  }
}
