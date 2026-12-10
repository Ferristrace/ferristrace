import { useMemo, useState } from 'react'
import { Card, CardHeader, CardKind, CardTitle } from '@/components/ui/card'
import { Segmented } from '@/components/ui/segmented'
import { Skeleton, Table, Td, Th, Tr } from '@/components/ui/misc'
import type { ClusterPod } from '@/data/infra'
import { useMetricSeries, type MetricQuery } from '@/data/metrics'
import { NOWHERE } from '@/data/placement'
import { because } from '@/auth/client'
import { cn } from '@/lib/utils'
import { ranked, stack, timesOf, topAndRest, type PodLine } from './podUsage'

export type Measure = 'memory' | 'cpu'

const MIB = 1024 * 1024
const SHOWN = 8
const TOP = 5
const HEIGHT = 200
const WIDTH = 600

const mib = (value: number) => (value >= 1024 ? `${(value / 1024).toFixed(1)} Gi` : `${value < 10 ? value.toFixed(1) : Math.round(value)} Mi`)
const milli = (value: number) => `${Math.round(value)}m`

const MEASURES: Record<Measure, { label: string; metric: string; scale: number; of: (pod: ClusterPod) => number | null; text: (value: number) => string }> = {
  memory: { label: 'Memory', metric: 'k8s.pod.memory.working_set', scale: 1 / MIB, of: (pod) => (pod.memory === null ? null : pod.memory / MIB), text: mib },
  cpu: { label: 'CPU', metric: 'k8s.pod.cpu.usage', scale: 1000, of: (pod) => (pod.cpu === null ? null : pod.cpu * 1000), text: milli },
}

const colour = (index: number, others: boolean) => (others ? 'var(--muted-foreground)' : `var(--svc-${(index % 8) + 1})`)
const clock = (ns: number) => new Date(ns / 1_000_000).toISOString().slice(11, 19)

function Spark({ line }: { line: PodLine | undefined }) {
  const values = line?.points.flatMap((p) => (p[1] === null ? [] : [p[1]])) ?? []
  if (values.length < 2 || !line) return <span className="text-faint-foreground">—</span>
  const t0 = line.points[0][0]
  const t1 = line.points[line.points.length - 1][0]
  const lo = Math.min(...values)
  const hi = Math.max(...values)
  const points = line.points
    .flatMap(([t, v]) => (v === null ? [] : [`${(((t - t0) / (t1 - t0 || 1)) * 88 + 1).toFixed(1)},${(17 - ((v - lo) / (hi - lo || 1)) * 15).toFixed(1)}`]))
    .join(' ')
  return (
    <svg width="90" height="18" aria-hidden className="block">
      <polyline points={points} fill="none" stroke="var(--svc-1)" strokeWidth="1.25" strokeLinejoin="round" />
    </svg>
  )
}

function PodRows({ pods, lines, measure }: { pods: ClusterPod[]; lines: PodLine[]; measure: Measure }) {
  const [all, setAll] = useState(false)
  const of = MEASURES[measure].of
  const rows = ranked(pods, of, (pod) => pod.name)
  const top = Math.max(0, ...rows.map((pod) => of(pod) ?? 0))
  const shown = all ? rows : rows.slice(0, SHOWN)
  const byPod = new Map(lines.map((line) => [line.pod, line]))
  const hidden = rows.length - shown.length
  const cell = (pod: ClusterPod, which: Measure) => {
    const value = MEASURES[which].of(pod)
    return <Td numeric className={cn(which === measure ? 'font-semibold' : 'text-muted-foreground')}>{value === null ? '—' : MEASURES[which].text(value)}</Td>
  }
  return (
    <div className="min-w-0 overflow-x-auto">
      <Table>
        <thead>
          <tr>
            <Th>Pod</Th>
            <Th className="w-[28%]"><span className="sr-only">Share</span></Th>
            <Th numeric aria-sort={measure === 'memory' ? 'descending' : 'none'}>Memory{measure === 'memory' ? ' ↓' : ''}</Th>
            <Th numeric aria-sort={measure === 'cpu' ? 'descending' : 'none'}>CPU{measure === 'cpu' ? ' ↓' : ''}</Th>
            <Th>Window</Th>
          </tr>
        </thead>
        <tbody>
          {shown.map((pod) => {
            const value = of(pod)
            return (
              <Tr key={`${pod.namespace}/${pod.name}`}>
                <Td className="max-w-[260px]">
                  <div className="truncate font-mono text-control" title={pod.name}>{pod.name}</div>
                  <div className="truncate text-micro text-muted-foreground">{pod.namespace}</div>
                </Td>
                <Td>
                  <div className="h-1.5 w-full min-w-[60px] rounded-full bg-muted">
                    {value !== null && top > 0 ? <div className="h-full rounded-full bg-series" style={{ width: `${Math.max(1.5, (value / top) * 100)}%` }} /> : null}
                  </div>
                </Td>
                {cell(pod, 'memory')}
                {cell(pod, 'cpu')}
                <Td><Spark line={byPod.get(pod.name)} /></Td>
              </Tr>
            )
          })}
        </tbody>
      </Table>
      {hidden > 0 || all ? (
        <button type="button" onClick={() => setAll(!all)} className="cursor-pointer px-3 py-2 text-caption text-accent-text hover:underline">
          {all ? 'Show the top 8' : `Show ${hidden} more pod${hidden === 1 ? '' : 's'}`}
        </button>
      ) : null}
    </div>
  )
}

function Stacked({ lines, text, aria }: { lines: PodLine[]; text: (value: number) => string; aria: string }) {
  const [hover, setHover] = useState<number | null>(null)
  const times = useMemo(() => timesOf(lines), [lines])
  const layers = useMemo(() => stack(lines, times), [lines, times])
  const hi = Math.max(1e-9, ...(layers.at(-1)?.upper ?? [0]))
  const x = (i: number) => (times.length > 1 ? (i / (times.length - 1)) * WIDTH : WIDTH / 2)
  const y = (v: number) => HEIGHT - (v / hi) * HEIGHT
  const others = (i: number) => lines[i].others === true

  const onMove = (event: React.MouseEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect()
    if (box.width === 0 || times.length === 0) return
    setHover(Math.round(((event.clientX - box.left) / box.width) * (times.length - 1)))
  }

  const rows = hover === null ? [] : layers.map((layer, i) => ({ key: layer.key, value: layer.values[hover], tint: colour(i, others(i)) })).filter((row) => row.value !== null).sort((a, b) => (b.value ?? 0) - (a.value ?? 0))
  const total = rows.reduce((sum, row) => sum + (row.value ?? 0), 0)

  return (
    <div className="flex min-w-0 flex-col gap-2">
      <div className="grid grid-cols-[52px_minmax(0,1fr)] gap-1.5">
        <div className="flex flex-col justify-between text-right font-mono text-micro tabular-nums text-chart-axis" style={{ height: HEIGHT }}>
          <span>{text(hi)}</span>
          <span>{text(hi / 2)}</span>
          <span>0</span>
        </div>
        <div className="relative" onMouseMove={onMove} onMouseLeave={() => setHover(null)}>
          <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" width="100%" height={HEIGHT} role="img" aria-label={aria} className="block overflow-visible">
            <line x1="0" y1="0.5" x2={WIDTH} y2="0.5" stroke="var(--chart-grid)" vectorEffect="non-scaling-stroke" />
            <line x1="0" y1={HEIGHT / 2} x2={WIDTH} y2={HEIGHT / 2} stroke="var(--chart-grid)" vectorEffect="non-scaling-stroke" />
            <line x1="0" y1={HEIGHT - 0.5} x2={WIDTH} y2={HEIGHT - 0.5} stroke="var(--border)" vectorEffect="non-scaling-stroke" />
            {layers.map((layer, i) => {
              const top = layer.upper.map((v, n) => `${x(n).toFixed(1)},${y(v).toFixed(1)}`)
              const bottom = layer.lower.map((v, n) => `${x(n).toFixed(1)},${y(v).toFixed(1)}`).reverse()
              return <polygon key={layer.key} points={[...top, ...bottom].join(' ')} fill={colour(i, others(i))} fillOpacity="0.45" stroke={colour(i, others(i))} strokeWidth="1.25" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
            })}
            {hover !== null ? <line x1={x(hover)} x2={x(hover)} y1="0" y2={HEIGHT} stroke="var(--muted-foreground)" strokeDasharray="3 3" vectorEffect="non-scaling-stroke" /> : null}
          </svg>
          {hover !== null && rows.length > 0 ? (
            <div role="tooltip" className="pointer-events-none absolute top-0 z-10 flex min-w-[200px] max-w-[320px] flex-col gap-0.5 rounded-md border bg-popover px-2 py-1.5 text-caption text-popover-foreground shadow-md" style={{ left: `${(x(hover) / WIDTH) * 100}%`, transform: x(hover) > WIDTH / 2 ? 'translateX(calc(-100% - 8px))' : 'translateX(8px)' }}>
              <span className="font-mono text-muted-foreground">{clock(times[hover])}</span>
              {rows.map((row) => (
                <span key={row.key} className="flex items-center gap-1.5">
                  <span className="size-2 shrink-0 rounded-sm" style={{ background: row.tint }} aria-hidden />
                  <span className="min-w-0 truncate font-mono" title={row.key}>{row.key}</span>
                  <span className="ml-auto shrink-0 whitespace-nowrap pl-3 font-mono font-semibold tabular-nums">{text(row.value ?? 0)}</span>
                </span>
              ))}
              <span className="mt-0.5 flex border-t pt-0.5 font-mono"><span>Total</span><span className="ml-auto font-semibold tabular-nums">{text(total)}</span></span>
            </div>
          ) : null}
        </div>
      </div>
      {times.length > 0 ? (
        <div className="flex justify-between pl-[58px] font-mono text-micro tabular-nums text-chart-axis">
          <span>{clock(times[0])}</span>
          <span>{clock(times[times.length - 1])}</span>
        </div>
      ) : null}
      <ul className="m-0 flex list-none flex-wrap gap-x-3 gap-y-1 p-0 pl-[58px]" aria-label="Legend">
        {lines.map((line, i) => (
          <li key={line.pod} className="inline-flex min-w-0 items-center gap-1.5 font-mono text-caption">
            <span className="size-2 shrink-0 rounded-sm" style={{ background: colour(i, others(i)) }} aria-hidden />
            <span className="truncate">{line.pod}</span>
          </li>
        ))}
      </ul>
    </div>
  )
}

export function UsageByPod({ node, cluster, rangeMs, pods, measure, onMeasure }: { node: string; cluster: string; rangeMs: number; pods: ClusterPod[]; measure: Measure; onMeasure: (measure: Measure) => void }) {
  const chosen = MEASURES[measure]
  const query = useMemo<MetricQuery>(() => ({ name: chosen.metric, rangeMs, fromMs: null, toMs: null, groupBy: ['k8s.pod.name'], agg: 'avg' }), [chosen.metric, rangeMs])
  const placement = useMemo(() => ({ ...NOWHERE, node, cluster }), [node, cluster])
  const { result, pending, failed } = useMetricSeries(query, placement)
  const lines = useMemo<PodLine[]>(
    () =>
      (result?.series ?? [])
        .filter((line) => line.labels['k8s.pod.name'])
        .map((line) => ({ pod: line.labels['k8s.pod.name'], points: line.points.map(([t, v]) => [t, v === null ? null : v * chosen.scale]) })),
    [result, chosen.scale],
  )
  const top = useMemo(() => topAndRest(lines, TOP), [lines])
  const empty = !pending && !failed && !lines.some((line) => line.points.some(([, v]) => v !== null))

  return (
    <Card className="flex min-w-0 flex-col">
      <CardHeader>
        <CardTitle className="m-0">Usage by pod</CardTitle>
        <CardKind>Top {TOP} stacked</CardKind>
        <span className="flex-1" />
        <Segmented size="sm" label="Measure" value={measure} onChange={onMeasure} options={[{ value: 'memory', label: 'Memory' }, { value: 'cpu', label: 'CPU' }]} />
      </CardHeader>
      <div className="grid gap-4 p-3 xl:grid-cols-2">
        <PodRows pods={pods} lines={lines} measure={measure} />
        {pending ? (
          <div className="flex h-[220px] flex-col justify-end gap-2"><Skeleton className="w-full" /><Skeleton className="w-2/3" /></div>
        ) : failed ? (
          <p className="m-0 flex h-[120px] items-center text-control text-muted-foreground">{because(failed, 'The series could not be read.')}</p>
        ) : empty ? (
          <p className="m-0 flex h-[120px] items-center text-control text-muted-foreground">No {chosen.metric} for this node in the window. The kubeletstats receiver sends it.</p>
        ) : (
          <Stacked lines={top} text={chosen.text} aria={`${chosen.label} of the ${TOP} largest pods on ${node}, stacked, over the window`} />
        )}
      </div>
    </Card>
  )
}
