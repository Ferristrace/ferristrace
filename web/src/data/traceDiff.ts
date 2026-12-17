import type { Span, TraceRow } from '@/data/traces'

export type Change = 'slower' | 'faster' | 'same' | 'appeared' | 'disappeared'

export type Compared = {
  key: string
  depth: number
  name: string
  svc: string
  slow: Span | null
  base: Span | null
  change: Change
  deltaUs: number
}

export type Tally = Record<Change, number>

export const NOTICEABLE_US = 1000
export const NOTICEABLE_RATIO = 0.2

export function changeOf(slowUs: number, baseUs: number): Change {
  const delta = slowUs - baseUs
  if (Math.abs(delta) < NOTICEABLE_US || Math.abs(delta) < baseUs * NOTICEABLE_RATIO) return 'same'
  return delta > 0 ? 'slower' : 'faster'
}

function childrenOf(spans: Span[]): { roots: Span[]; kids: Map<string, Span[]> } {
  const kids = new Map<string, Span[]>()
  const roots: Span[] = []
  for (const span of spans) {
    if (span.parent === null) roots.push(span)
    else kids.set(span.parent, [...(kids.get(span.parent) ?? []), span])
  }
  return { roots, kids }
}

function labelled(spans: Span[]): [string, Span][] {
  const seen = new Map<string, number>()
  return [...spans]
    .sort((a, b) => a.startUs - b.startUs)
    .map((span) => {
      const label = `${span.svc}\u0000${span.name}`
      const nth = seen.get(label) ?? 0
      seen.set(label, nth + 1)
      return [`${label}#${nth}`, span]
    })
}

export function compared(slow: Span[], base: Span[]): Compared[] {
  const a = childrenOf(slow)
  const b = childrenOf(base)
  const out: Compared[] = []
  const walk = (left: Span[], right: Span[], depth: number, path: string) => {
    const others = new Map(labelled(right))
    for (const [label, span] of labelled(left)) {
      const other = others.get(label) ?? null
      others.delete(label)
      const key = `${path}/${label}`
      out.push({
        key,
        depth,
        name: span.name,
        svc: span.svc,
        slow: span,
        base: other,
        change: other ? changeOf(span.durationUs, other.durationUs) : 'appeared',
        deltaUs: span.durationUs - (other?.durationUs ?? 0),
      })
      walk(a.kids.get(span.id) ?? [], other ? b.kids.get(other.id) ?? [] : [], depth + 1, key)
    }
    for (const [label, other] of others) {
      const key = `${path}/${label}`
      out.push({ key, depth, name: other.name, svc: other.svc, slow: null, base: other, change: 'disappeared', deltaUs: -other.durationUs })
      walk([], b.kids.get(other.id) ?? [], depth + 1, key)
    }
  }
  walk(a.roots, b.roots, 0, '')
  return out
}

export function tallied(rows: Compared[]): Tally {
  const tally: Tally = { slower: 0, faster: 0, same: 0, appeared: 0, disappeared: 0 }
  for (const row of rows) tally[row.change] += 1
  return tally
}

export const sameEndpoint = (row: Pick<TraceRow, 'svc' | 'root'>, of: Pick<TraceRow, 'svc' | 'root'>) => row.svc === of.svc && row.root === of.root

export function typical(rows: TraceRow[], of: Pick<TraceRow, 'id' | 'svc' | 'root'>): TraceRow | null {
  const peers = rows
    .filter((row) => row.id !== of.id && row.status !== 'error' && sameEndpoint(row, of))
    .sort((x, y) => x.durationMs - y.durationMs)
  return peers.length === 0 ? null : peers[Math.floor((peers.length - 1) / 2)]
}
