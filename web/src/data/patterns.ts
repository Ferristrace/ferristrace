import { useQuery } from '@tanstack/react-query'
import { json, post } from '@/auth/client'
import { useOrganisations } from '@/auth/session'
import { useScope } from '@/lib/scope'
import type { Sev } from '@/lib/otel'
import type { Placement } from '@/data/placement'
import { searchBody } from '@/data/logs'
import type { Node } from '@/lib/queryLang'
import { boundsOf, useZoom, zoomKey } from '@/lib/bounds'

export type LogPattern = {
  template: string
  count: number
  new: boolean
  first_ns: number
  last_ns: number
  severity: Sev
  sample: string
}

type PatternPage = { patterns: LogPattern[] }

const FRESH_MS = 15_000
const LIMIT = 100
const MASK = /<(?:n|uuid|ip|hex)>/g
const MIN_LITERAL = 3

export function pieces(template: string): { text: string; mask: boolean }[] {
  const out: { text: string; mask: boolean }[] = []
  let at = 0
  for (const found of template.matchAll(MASK)) {
    const start = found.index ?? 0
    if (start > at) out.push({ text: template.slice(at, start), mask: false })
    out.push({ text: found[0], mask: true })
    at = start + found[0].length
  }
  if (at < template.length) out.push({ text: template.slice(at), mask: false })
  return out
}

export function literalOf(template: string): string | null {
  let best = ''
  for (const piece of pieces(template)) {
    if (piece.mask) continue
    const text = piece.text.trim()
    if (text.length > best.length) best = text
  }
  return best.length >= MIN_LITERAL ? best : null
}

export function usePatterns(items: Node[], rangeMs: number, placement: Placement, enabled: boolean) {
  const { active } = useOrganisations()
  const { project } = useScope()
  const zoom = useZoom()
  const found = useQuery({
    queryKey: ['logs-patterns', active?.org, project, rangeMs, items, placement, zoomKey(zoom)],
    enabled: Boolean(active) && enabled,
    staleTime: FRESH_MS,
    queryFn: async () => {
      const body = searchBody(items, boundsOf(rangeMs, zoom), project, placement)
      body.limit = LIMIT
      return json<PatternPage>(await post(`/api/orgs/${active?.org}/logs/patterns`, body))
    },
  })
  return {
    patterns: found.data?.patterns ?? [],
    loading: found.isFetching,
    pending: found.isPending,
    failed: found.error,
  }
}
