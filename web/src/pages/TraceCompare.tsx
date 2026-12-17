import { ArrowLeftRight } from 'lucide-react'
import { useNavigate as useRouterNavigate } from '@tanstack/react-router'
import { Link, useSearchParam } from '@/lib/router'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { NativeSelect } from '@/components/ui/input'
import { EmptyState, ServiceDot, svcBg } from '@/components/ft/bits'
import { NOWHERE } from '@/data/placement'
import { ANY, useTrace, useTraces, type Span, type TraceRow } from '@/data/traces'
import { compared, sameEndpoint, tallied, typical, type Compared } from '@/data/traceDiff'
import { because } from '@/auth/client'
import { dur, stamp } from '@/lib/format'
import { cn } from '@/lib/utils'
import { NotFound } from './NotFound'

const PEERS = 200

const GRID = 'grid grid-cols-[minmax(0,1fr)_72px_72px_96px] items-center md:grid-cols-[minmax(200px,300px)_minmax(0,1fr)_72px_minmax(0,1fr)_72px_96px]'

export function TraceCompare() {
  const slowId = useSearchParam('slow')
  const baseParam = useSearchParam('base')
  const route = useRouterNavigate()
  const slow = useTrace(slowId)
  const endpoint = slow.row
  const peers = useTraces({ ...ANY, service: endpoint?.svc ?? '', name: endpoint?.root ?? '', limit: PEERS }, NOWHERE, [], Boolean(endpoint))
  const median = endpoint ? typical(peers.rows, endpoint) : null
  const baseId = baseParam ?? median?.id
  const base = useTrace(baseId)

  const search = (next: Record<string, string | undefined>) =>
    void route({ to: '.' as never, search: ((was: Record<string, unknown>) => ({ ...was, ...next })) as never, replace: true })

  if (!slowId) {
    return <EmptyState title="Pick a slow trace first" actions={<Button asChild size="sm"><Link to="/traces">Open traces</Link></Button>}>Open a slow trace, then choose Compare to see it next to a normal one.</EmptyState>
  }
  if (slow.pending) return null
  if (slow.failed) return <EmptyState title="The slow trace could not be read">{because(slow.failed, 'The span store did not answer')}</EmptyState>
  if (!endpoint) return <NotFound />

  const options = peers.rows.filter((row) => row.id !== endpoint.id && sameEndpoint(row, endpoint)).sort((a, b) => a.durationMs - b.durationMs)
  const chosen = base.row
  const listed = chosen && !options.some((row) => row.id === chosen.id) ? [chosen, ...options] : options
  const rows = chosen ? compared(slow.spans, base.spans) : []
  const tally = tallied(rows)
  const scaleUs = Math.max(endpoint.durationMs, chosen?.durationMs ?? 0) * 1000 || 1

  return (
    <>
      <nav aria-label="Breadcrumb" className="text-control"><Link to="/traces" className="underline underline-offset-2">Traces</Link><span className="text-faint-foreground"> / </span><span>Compare</span></nav>
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="text-title">{endpoint.root}</h1>
        <span className="inline-flex items-center gap-1.5 text-caption text-muted-foreground"><ServiceDot name={endpoint.svc} />{endpoint.svc}</span>
        <span className="flex-1" />
        {chosen ? <Button size="sm" variant="outline" onClick={() => search({ slow: chosen.id, base: endpoint.id })}><ArrowLeftRight />Swap</Button> : null}
      </div>
      <div className="grid gap-3 md:grid-cols-2">
        <Summary title="Normal" row={chosen}>
          {listed.length > 0 ? (
            <NativeSelect aria-label="Normal trace" value={chosen?.id ?? ''} onChange={(event) => search({ base: event.target.value })} className="h-8">
              {chosen ? null : <option value="">Pick a trace</option>}
              {listed.map((row) => <option key={row.id} value={row.id}>{row.dur} · {row.start}{row.id === median?.id ? ' · median' : ''}{row.status === 'error' ? ' · failed' : ''}</option>)}
            </NativeSelect>
          ) : null}
          {chosen ? null : base.failed ? (
            <span className="text-caption text-destructive-text">{because(base.failed, 'This trace could not be read.')}</span>
          ) : peers.loading || (baseId && base.pending) ? (
            <span className="text-caption text-muted-foreground">Looking for a normal trace…</span>
          ) : !baseId ? (
            <span className="text-caption text-muted-foreground">No other trace of this endpoint in this window.</span>
          ) : null}
        </Summary>
        <Summary title="Slow" row={endpoint} />
      </div>
      {chosen ? (
        <>
          {!sameEndpoint(chosen, endpoint) ? <p role="status" className="m-0 text-caption text-warning-text">These two traces are not from the same endpoint, so most spans will not pair up.</p> : null}
          <p className="m-0 text-control">
            <Total slowMs={endpoint.durationMs} baseMs={chosen.durationMs} />
            <span className="text-muted-foreground"> · {tally.slower} slower · {tally.appeared} appeared · {tally.disappeared} disappeared · {tally.faster} faster</span>
          </p>
          <Card className="overflow-hidden">
            <div className={cn(GRID, 'border-b bg-panel-head text-caption font-semibold text-muted-foreground')}>
              <span className="px-3 py-2">Span</span>
              <span className="border-l border-border-subtle px-2 py-2 max-md:hidden">Normal</span>
              <span className="px-2 py-2 text-right">Normal</span>
              <span className="border-l border-border-subtle px-2 py-2 max-md:hidden">Slow</span>
              <span className="px-2 py-2 text-right">Slow</span>
              <span className="px-3 py-2 text-right">Change</span>
            </div>
            <div role="table" aria-label="Spans compared">
              {rows.map((row) => <Line key={row.key} row={row} scaleUs={scaleUs} />)}
            </div>
          </Card>
        </>
      ) : null}
    </>
  )
}

function Summary({ title, row, children }: { title: string; row: TraceRow | undefined; children?: React.ReactNode }) {
  return (
    <Card className="flex flex-col gap-2 p-3">
      <span className="text-caption font-semibold text-muted-foreground">{title}</span>
      {row ? (
        <span className="flex flex-wrap items-baseline gap-x-3 gap-y-1 text-control">
          <span className="font-mono font-semibold">{row.dur}</span>
          <span>{row.spans} span{row.spans === 1 ? '' : 's'}</span>
          <span className="text-muted-foreground">{stamp(row.startedAtMs)}</span>
          <Link to={`/traces/${row.id}`} className="font-mono text-caption">{row.id.slice(0, 8)}…</Link>
        </span>
      ) : null}
      {children}
    </Card>
  )
}

function Total({ slowMs, baseMs }: { slowMs: number; baseMs: number }) {
  const delta = slowMs - baseMs
  if (delta <= 0) return <span>The slow trace is not slower than this one.</span>
  return <span>Slower by <span className="font-mono font-semibold">{dur(delta)}</span>{baseMs > 0 ? <span className="font-mono"> (×{(slowMs / baseMs).toFixed(1)})</span> : null}</span>
}

function Bar({ span, scaleUs }: { span: Span | null; scaleUs: number }) {
  return (
    <span role="cell" className="relative h-8 border-l border-border-subtle bg-[linear-gradient(to_right,var(--border-subtle)_1px,transparent_1px)] bg-[length:25%_100%] max-md:hidden">
      {span ? <span className={cn('absolute top-[10px] h-3 min-w-[2px] rounded-[2px]', svcBg(span.svc))} style={{ left: `${(span.startUs / scaleUs) * 100}%`, width: `${Math.max((span.durationUs / scaleUs) * 100, 0.2)}%` }} /> : null}
    </span>
  )
}

function Line({ row, scaleUs }: { row: Compared; scaleUs: number }) {
  const gone = row.change === 'disappeared'
  return (
    <div role="row" data-change={row.change} className={cn(GRID, 'border-b border-border-subtle text-control', gone && 'text-muted-foreground')}>
      <span role="cell" className={cn('flex min-w-0 items-center gap-1.5 py-1.5 pr-2', row.change === 'slower' && 'text-destructive-text')} style={{ paddingLeft: 12 + row.depth * 16 }}>
        <ServiceDot name={row.svc} /><span className="truncate">{row.name}</span>
      </span>
      <Bar span={row.base} scaleUs={scaleUs} />
      <span role="cell" className="px-2 text-right font-mono">{row.base ? row.base.dur : '—'}</span>
      <Bar span={row.slow} scaleUs={scaleUs} />
      <span role="cell" className="px-2 text-right font-mono">{row.slow ? row.slow.dur : '—'}</span>
      <span role="cell" className="flex justify-end px-3"><Marker row={row} /></span>
    </div>
  )
}

function Marker({ row }: { row: Compared }) {
  switch (row.change) {
    case 'slower': return <Badge variant="destructive" mono>+{dur(row.deltaUs / 1000)}</Badge>
    case 'faster': return <Badge variant="success" mono>−{dur(-row.deltaUs / 1000)}</Badge>
    case 'appeared': return <Badge variant="warning">Appeared</Badge>
    case 'disappeared': return <Badge variant="outline">Disappeared</Badge>
    case 'same': return null
  }
}
