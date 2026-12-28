import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { del, get, json, put } from '@/auth/client'
import { useOrganisations } from '@/auth/session'
import { nothingYet } from './orgs'

export type Forge = 'github' | 'gitlab'

export const FORGES: { value: Forge; label: string }[] = [
  { value: 'github', label: 'GitHub' },
  { value: 'gitlab', label: 'GitLab' },
]

export type SourceLink = {
  service: string | null
  forge: Forge
  url: string
  tag_prefix: string
  runtime_root: string
  source_root: string
}

const key = (org: string | undefined, project: string | undefined) => ['source-links', org, project]

const at = (org: string | undefined, project: string | undefined) => `/api/orgs/${org}/projects/${project}/source-links`

export function useSourceLinks(project: string | undefined) {
  const found = useOrganisations()
  const { active } = found
  const { data, isPending, error } = useQuery({
    queryKey: key(active?.org, project),
    enabled: Boolean(active) && Boolean(project),
    staleTime: 60_000,
    queryFn: async () => (await json<{ links: SourceLink[] }>(await get(at(active?.org, project)))).links,
  })
  return { links: data, nothing: nothingYet(found, isPending, error, 'linked repositories') }
}

function useRelink<T>(project: string | undefined, send: (path: string, asked: T) => Promise<Response>) {
  const { active } = useOrganisations()
  const client = useQueryClient()
  return useMutation({
    mutationFn: async (asked: T) => (await json<{ links: SourceLink[] }>(await send(at(active?.org, project), asked))).links,
    onSuccess: (links) => client.setQueryData(key(active?.org, project), links),
  })
}

export const useLinkSource = (project: string | undefined) =>
  useRelink<SourceLink>(project, async (path, link) => put(path, link))

export const useUnlinkSource = (project: string | undefined) =>
  useRelink<string | null>(project, async (path, service) =>
    del(service === null ? path : `${path}?${new URLSearchParams({ service }).toString()}`),
  )

const SCP_STYLE = /^(?:ssh:\/\/)?[\w.-]+@([\w.-]+)[:/](?!\d+\/)(.+)$/

export function webUrlOf(typed: string): string {
  const url = typed.trim()
  const ssh = SCP_STYLE.exec(url)
  return ssh ? `https://${ssh[1]}/${ssh[2].replace(/^\/+/, '')}` : url
}

export function forgeOf(typed: string): Forge | null {
  let host: string
  try {
    host = new URL(webUrlOf(typed)).hostname
  } catch {
    return null
  }
  const names = host.split('.')
  if (names.includes('github')) return 'github'
  if (names.includes('gitlab')) return 'gitlab'
  return null
}

export function repositoryProblem(forge: Forge, typed: string): string | null {
  let url: URL
  try {
    url = new URL(webUrlOf(typed))
  } catch {
    return 'Give the address of the repository, like https://github.com/acme/shop'
  }
  if (url.protocol !== 'https:' && url.protocol !== 'http:') return 'The address must start with https://'
  if (url.username || url.password) return 'The address must hold no user name and no token'
  if (url.search || url.hash) return 'The address must stop after the name of the repository'
  const parts = url.pathname.split('/').filter(Boolean)
  if (forge === 'github' && parts.length !== 2) return 'A GitHub address ends with the owner and the repository, like /acme/shop'
  if (forge === 'gitlab' && parts.length < 2) return 'A GitLab address ends with the group and the project, like /acme/shop'
  return null
}

export const repositoryName = (url: string): string => new URL(url).pathname.slice(1)
