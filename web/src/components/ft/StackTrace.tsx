import { Fragment } from 'react'
import { repositoryName, type SourceLink } from '@/data/source'
import { refOf, type RanFrom, type TracedLine } from '@/lib/frames'

const SHORT_COMMIT = 12

const shortRef = (ref: string) => (/^[0-9a-f]{40,64}$/i.test(ref) ? ref.slice(0, SHORT_COMMIT) : ref)

export function whereFramesOpen(lines: TracedLine[], link: SourceLink | null, ran: RanFrom): string {
  if (!link) return 'as the sdk sent it'
  const name = repositoryName(link.url)
  const ref = refOf(link, ran)
  if (!ref) return `no link to ${name}: the span names no version`
  if (!lines.some((line) => line.href)) return `no frame is in the linked folder of ${name}`
  return `frames open ${name} at ${shortRef(ref)}`
}

export function StackTrace({ lines, className }: { lines: TracedLine[]; className?: string }) {
  return (
    <pre className={className}>
      {lines.map(({ text, frame, href }, at) => (
        <Fragment key={at}>
          {at > 0 ? '\n' : null}
          {frame && href ? (
            <>
              {text.slice(0, frame.from)}
              <a href={href} target="_blank" rel="noreferrer noopener">{text.slice(frame.from, frame.to)}</a>
              {text.slice(frame.to)}
            </>
          ) : text}
        </Fragment>
      ))}
    </pre>
  )
}
