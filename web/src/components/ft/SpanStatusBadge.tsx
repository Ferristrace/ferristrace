import type { ComponentProps } from 'react'
import { Badge } from '@/components/ui/badge'
import type { SpanStatus } from '@/data/traces'

const TONES = { ok: 'success', error: 'destructive', unset: 'neutral' } as const

export function SpanStatusBadge({ status, children, ...props }: Omit<ComponentProps<typeof Badge>, 'variant'> & { status: SpanStatus }) {
  return <Badge variant={TONES[status]} {...props}>{children ?? status.toUpperCase()}</Badge>
}
