import { ChevronRight, ListFilter } from 'lucide-react'
import { useMemo, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import { EmptyState, SeverityBadge } from '@/components/ft/bits'
import { ResultsCard } from '@/pages/explore/ResultsCard'
import { because } from '@/auth/client'
import { literalOf, pieces, type LogPattern } from '@/data/patterns'
import { msOf } from '@/data/logs'
import { cn } from '@/lib/utils'

const COLUMNS = 'grid-cols-[16px_96px_70px_minmax(0,1fr)_56px] max-md:grid-cols-[16px_72px_70px_minmax(0,1fr)]'

const stamp = (ns: number) => new Date(msOf(ns)).toLocaleString()

function Template({ template }: { template: string }) {
  return (
    <span className="min-w-0 break-all font-mono text-[12.5px] md:truncate">
      {pieces(template).map((piece, i) =>
        piece.mask
          ? <span key={i} className="mx-0.5 rounded-sm bg-muted px-1 text-muted-foreground">{piece.text}</span>
          : <span key={i}>{piece.text}</span>,
      )}
    </span>
  )
}

function PatternRow({ pattern, max, open, onToggle, onShow }: { pattern: LogPattern; max: number; open: boolean; onToggle: () => void; onShow: (literal: string) => void }) {
  const literal = literalOf(pattern.template)
  const share = max > 0 ? pattern.count / max : 0
  return (
    <div role="listitem" className="border-b border-border-subtle">
      <button type="button" aria-expanded={open} onClick={onToggle} className={cn('grid min-h-10 w-full cursor-pointer items-center gap-3 px-3 py-2 text-left hover:bg-row-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring', COLUMNS, open && 'bg-accent-subtle')}>
        <ChevronRight className={cn('size-3.5 text-muted-foreground transition-transform', open && 'rotate-90')} aria-hidden />
        <span className="flex flex-col items-end gap-1">
          <span className="font-mono text-caption">{pattern.count.toLocaleString('en-US')}</span>
          <span aria-hidden className="h-1 w-full overflow-hidden rounded-full bg-muted">
            <span className="block h-full rounded-full bg-primary" style={{ width: `${Math.max(2, Math.round(share * 100))}%` }} />
          </span>
        </span>
        <SeverityBadge level={pattern.severity} />
        <Template template={pattern.template} />
        <span className="justify-self-end max-md:hidden">{pattern.new ? <Badge variant="warning">New</Badge> : null}</span>
      </button>
      {open ? (
        <div className="flex flex-col gap-2 border-t border-border-subtle bg-background px-3 py-3 pl-[40px]">
          {pattern.new ? <span className="md:hidden"><Badge variant="warning">New</Badge></span> : null}
          <pre className="m-0 whitespace-pre-wrap break-all font-mono text-[12.5px]">{pattern.sample}</pre>
          <dl className="m-0 grid max-w-[480px] grid-cols-[96px_1fr] gap-x-3 text-caption">
            <dt className="py-0.5 text-muted-foreground">First seen</dt>
            <dd className="m-0 py-0.5 font-mono">{stamp(pattern.first_ns)}</dd>
            <dt className="py-0.5 text-muted-foreground">Last seen</dt>
            <dd className="m-0 py-0.5 font-mono">{stamp(pattern.last_ns)}</dd>
          </dl>
          {literal !== null ? (
            <div>
              <Button variant="outline" size="sm" onClick={() => onShow(literal)}><ListFilter aria-hidden />Show these lines</Button>
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}

export function PatternsCard({ patterns, pending, loading, failed, onShow }: { patterns: LogPattern[]; pending: boolean; loading: boolean; failed: unknown; onShow: (literal: string) => void }) {
  const [open, setOpen] = useState<string | null>(null)
  const [freshOnly, setFreshOnly] = useState(false)
  const fresh = useMemo(() => patterns.filter((pattern) => pattern.new).length, [patterns])
  const max = useMemo(() => patterns.reduce((top, pattern) => Math.max(top, pattern.count), 0), [patterns])
  const shown = freshOnly && fresh > 0 ? patterns.filter((pattern) => pattern.new) : patterns

  if (failed) {
    return <EmptyState title="The patterns could not be read">{because(failed, 'The log store did not answer.')}</EmptyState>
  }
  if (patterns.length === 0) {
    return (
      <EmptyState title={pending || loading ? 'Grouping the logs…' : 'No log lines in this window'}>
        {pending || loading ? 'Asking the log store.' : 'Nothing arrived in the window you are looking at. Try a wider one.'}
      </EmptyState>
    )
  }

  return (
    <ResultsCard title={`${patterns.length.toLocaleString('en-US')} pattern${patterns.length === 1 ? '' : 's'}`} note="Most frequent first · New means not seen in the period before">
      {fresh > 0 ? (
        <div className="flex items-center border-b border-border-subtle px-3 py-1">
          <Switch checked={freshOnly} onCheckedChange={setFreshOnly} label={`New only (${fresh.toLocaleString('en-US')})`} />
        </div>
      ) : null}
      <div aria-hidden className={cn('grid h-9 items-center gap-3 border-b bg-panel-head px-3 text-caption font-semibold', COLUMNS)}>
        <span />
        <span className="text-right">Count</span>
        <span>Severity</span>
        <span>Pattern</span>
        <span className="max-md:hidden" />
      </div>
      <div role="list" aria-label="Log patterns">
        {shown.map((pattern) => (
          <PatternRow key={pattern.template} pattern={pattern} max={max} open={open === pattern.template} onToggle={() => setOpen(open === pattern.template ? null : pattern.template)} onShow={onShow} />
        ))}
      </div>
    </ResultsCard>
  )
}
