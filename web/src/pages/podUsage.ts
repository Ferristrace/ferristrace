export type Point = [number, number | null]
export type PodLine = { pod: string; points: Point[]; others?: true }
export type Layer = { key: string; values: (number | null)[]; lower: number[]; upper: number[] }

export function lastValue(points: Point[]): number | null {
  for (let i = points.length - 1; i >= 0; i--) if (points[i][1] !== null) return points[i][1]
  return null
}

export function byLatest(lines: PodLine[]): PodLine[] {
  return [...lines].sort((a, b) => (lastValue(b.points) ?? -1) - (lastValue(a.points) ?? -1) || a.pod.localeCompare(b.pod))
}

export const othersLabel = (count: number) => `${count} other${count === 1 ? '' : 's'}`

export function topAndRest(lines: PodLine[], keep: number): PodLine[] {
  const ranked = byLatest(lines)
  if (ranked.length <= keep + 1) return ranked
  const rest = ranked.slice(keep)
  const times = timesOf(rest)
  const points: Point[] = times.map((t) => {
    let sum: number | null = null
    for (const line of rest) {
      const value = line.points.find((p) => p[0] === t)?.[1] ?? null
      if (value !== null) sum = (sum ?? 0) + value
    }
    return [t, sum]
  })
  return [...ranked.slice(0, keep), { pod: othersLabel(rest.length), points, others: true }]
}

export function timesOf(lines: PodLine[]): number[] {
  return [...new Set(lines.flatMap((line) => line.points.map((p) => p[0])))].sort((a, b) => a - b)
}

export function stack(lines: PodLine[], times: number[]): Layer[] {
  const floor = times.map(() => 0)
  return lines.map((line) => {
    const at = new Map(line.points.map((p) => [p[0], p[1]]))
    const values = times.map((t) => at.get(t) ?? null)
    const lower = [...floor]
    values.forEach((value, i) => (floor[i] += value ?? 0))
    return { key: line.pod, values, lower, upper: [...floor] }
  })
}

export function ranked<T>(items: T[], value: (item: T) => number | null, name: (item: T) => string): T[] {
  return [...items].sort((a, b) => (value(b) ?? -1) - (value(a) ?? -1) || name(a).localeCompare(name(b)))
}
