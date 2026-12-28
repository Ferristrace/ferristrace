import type { SourceLink } from '@/data/source'

export type RanFrom = { version: string | null; revision: string | null }

export type Frame = { path: string; line: number; from: number; to: number; packaged: boolean }

export type TracedLine = { text: string; frame: Frame | null; href: string | null }

const LONGEST_LINE = 500

const JVM = /^\s*at (?:[^\s/(]*\/)*(?<type>[\w$.]+)\.[^\s.(]+\((?<link>(?<file>\w+\.(?:java|kt)):(?<line>\d+))\)/d

const SHAPES = [
  /^\s*File (?<link>"(?<path>[^"]+)", line (?<line>\d+))/d,
  /^\s*#\d+ (?<link>(?<path>\S.*?)\((?<line>\d+)\)): /d,
  /^\s*at .* in (?<link>(?<path>\S.*):line (?<line>\d+))\s*$/d,
  /^\s*at (?:.* )?\((?<link>(?<path>\S.*?):(?<line>\d+)(?::\d+)?)\)\s*$/d,
  /^\s*at (?:async )?(?<link>(?<path>\S.*?):(?<line>\d+)(?::\d+)?)\s*$/d,
  /^\s*(?<link>(?<path>\S.*\.go):(?<line>\d+))(?: \+0x[0-9a-f]+)?\s*$/d,
  /^\s*(?:from |\d+: from )?(?<link>(?<path>\S.*?\.(?:rb|erb|rake)):(?<line>\d+))(?::in |$)/d,
  /^thread .* panicked at (?<link>(?<path>\S.*?):(?<line>\d+):\d+):?\s*$/d,
]

export function frameOf(text: string): Frame | null {
  if (text.length > LONGEST_LINE) return null
  const jvm = JVM.exec(text)
  if (jvm?.groups && jvm.indices?.groups) {
    const { type, file, line } = jvm.groups
    const [from, to] = jvm.indices.groups.link
    return { path: [...type.split('.').slice(0, -1), file].join('/'), line: Number(line), from, to, packaged: true }
  }
  for (const shape of SHAPES) {
    const found = shape.exec(text)
    if (!found?.groups || !found.indices?.groups) continue
    const { path, line } = found.groups
    const [from, to] = found.indices.groups.link
    return { path, line: Number(line), from, to, packaged: path.endsWith('.go') }
  }
  return null
}

type Spelled = { absolute: boolean; parts: string[] }

function unfiled(path: string): string {
  if (!path.startsWith('file:///')) return path
  try {
    return decodeURIComponent(path.slice('file://'.length)).replace(/^\/(?=[A-Za-z]:\/)/, '')
  } catch {
    return path
  }
}

function spelled(typed: string): Spelled | null {
  const path = unfiled(typed.trim()).replace(/\\/g, '/')
  if (/[<>]/.test(path)) return null
  const drive = /^[A-Za-z]:\//.test(path)
  if (!drive && /^[A-Za-z][\w+.-]*:/.test(path)) return null
  const parts: string[] = []
  for (const part of path.split('/')) {
    if (part === '' || part === '.') continue
    if (part !== '..') parts.push(part)
    else if (parts.pop() === undefined) return null
  }
  if (drive) parts[0] = parts[0].toLowerCase()
  return { absolute: drive || path.startsWith('/'), parts }
}

function under(root: string[], path: string[]): string[] | null {
  return root.every((part, at) => path[at] === part) ? path.slice(root.length) : null
}

const NOT_OURS = new Set(['node_modules', 'site-packages', 'dist-packages', 'vendor', 'dist'])

const ours = (part: string) => !NOT_OURS.has(part) && !part.startsWith('.')

const namesAFile = (part: string) => /[^.]\.\w+$/.test(part)

export function sourcePath(link: SourceLink, frame: Frame): string | null {
  const path = spelled(frame.path)
  const root = spelled(link.runtime_root)
  if (!path || !root) return null
  const rootless = root.parts.length === 0 && !root.absolute
  let inside: string[] | null
  if (path.absolute === root.absolute) inside = rootless && frame.packaged ? null : under(root.parts, path.parts)
  else inside = root.absolute && !frame.packaged ? path.parts : null
  if (!inside?.length || !inside.every(ours) || !namesAFile(inside[inside.length - 1])) return null
  return [...link.source_root.split('/').filter(Boolean), ...inside].join('/')
}

const COMMIT = /^(?=.*[a-f])(?:[0-9a-f]{7,40}|[0-9a-f]{64})$/i

export function refOf(link: SourceLink, ran: RanFrom): string | null {
  const revision = ran.revision?.trim()
  if (revision) return revision
  const version = ran.version?.trim()
  if (!version) return null
  return COMMIT.test(version) || version.startsWith(link.tag_prefix) ? version : `${link.tag_prefix}${version}`
}

export const linkOf = (links: SourceLink[], service: string): SourceLink | null =>
  links.find((one) => one.service === service) ?? links.find((one) => one.service === null) ?? null

const escaped = (path: string) => path.split('/').map(encodeURIComponent).join('/')

export function fileUrl(link: SourceLink, ref: string, path: string, line: number): string {
  const blob = link.forge === 'gitlab' ? '-/blob' : 'blob'
  return `${link.url}/${blob}/${escaped(ref)}/${escaped(path)}#L${line}`
}

export function traced(stack: string, link: SourceLink | null, ran: RanFrom): TracedLine[] {
  const ref = link ? refOf(link, ran) : null
  return stack.split('\n').map((text) => {
    const frame = link && ref ? frameOf(text) : null
    const path = link && frame ? sourcePath(link, frame) : null
    return { text, frame, href: link && ref && frame && path ? fileUrl(link, ref, path, frame.line) : null }
  })
}
