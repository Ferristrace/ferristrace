const ROWS = [
  '......D...D..',
  '.....DD...DD.',
  '.....DWEWEWD.',
  'YYY..DOOOOOD.',
  '.BBBOOOOOOOOO',
  'CCC..OOOOOOO.',
  '.....D.OOO.D.',
]

const INK: Record<string, string> = { D: '#3730a3', O: '#6366f1', Y: '#a5b4fc', E: '#0c0c0e', W: '#f5f5f4', B: '#2fb394', C: '#e8893c' }

export function Logo({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox={`0 0 ${ROWS[0].length} ${ROWS.length}`} shapeRendering="crispEdges" aria-hidden>
      {ROWS.flatMap((row, y) => [...row].map((ink, x) => (INK[ink] ? <rect key={`${x}-${y}`} x={x} y={y} width={1} height={1} fill={INK[ink]} /> : null)))}
    </svg>
  )
}
