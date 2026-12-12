import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { del, get, json, post } from '@/auth/client'
import { useOrganisations } from '@/auth/session'
import { nothingYet } from './orgs'

export type KeyScope = 'ingest' | 'read'

export const KEY_SCOPES: KeyScope[] = ['ingest', 'read']

export type ApiKey = {
  id: string
  name: string
  prefix: string
  project: string | null
  scopes: KeyScope[]
  created_at_ms: number
  created_by: string | null
  last_used_at_ms: number | null
  expires_at_ms: number | null
}

export type IssuedKey = { key: ApiKey; secret: string }

const key = (org: string | undefined) => ['org', org, 'keys']

export function useKeys() {
  const found = useOrganisations()
  const { active } = found
  const { data, isPending, error } = useQuery({
    queryKey: key(active?.org),
    enabled: Boolean(active),
    staleTime: 30_000,
    queryFn: async () => (await json<{ keys: ApiKey[] }>(await get(`/api/orgs/${active?.org}/keys`))).keys,
  })
  return { keys: data, nothing: nothingYet(found, isPending, error, 'api keys') }
}

function useRefreshing<T, R>(send: (org: string, asked: T) => Promise<R>) {
  const { active } = useOrganisations()
  const client = useQueryClient()
  return useMutation({
    mutationFn: async (asked: T) => send(active?.org ?? '', asked),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: key(active?.org) })
      void client.invalidateQueries({ queryKey: ['projects', active?.org] })
    },
  })
}

export const useIssueKey = () =>
  useRefreshing<{ name: string; scopes: KeyScope[]; project: string | null; expires_at_ms?: number }, IssuedKey>(async (org, asked) =>
    json(await post(`/api/orgs/${org}/keys`, asked)),
  )

export const useRevokeKey = () =>
  useRefreshing<string, void>(async (org, id) => {
    await del(`/api/orgs/${org}/keys/${id}`)
  })

export function expiryEndOfDay(day: string): number | null {
  const found = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day)
  if (!found) return null
  const [year, month, date] = [Number(found[1]), Number(found[2]), Number(found[3])]
  const end = new Date(year, month - 1, date, 23, 59, 59, 999)
  if (end.getFullYear() !== year || end.getMonth() !== month - 1 || end.getDate() !== date) return null
  return end.getTime()
}

export function expiryProblem(day: string, now: number): string | null {
  if (day === '') return null
  const at = expiryEndOfDay(day)
  if (at === null) return 'the expiry is not a valid date'
  return at <= now ? 'the expiry must be in the future' : null
}

export const keyExpired = (key: Pick<ApiKey, 'expires_at_ms'>, now: number) => key.expires_at_ms !== null && key.expires_at_ms <= now

export const KEY_NAME_MAX_BYTES = 64

export function keyNameProblem(name: string): string | null {
  const kept = name.trim()
  if (new TextEncoder().encode(kept).length > KEY_NAME_MAX_BYTES) {
    return `a key name can be at most ${KEY_NAME_MAX_BYTES} bytes`
  }
  if (kept.length === 0) return 'a key needs a name'
  return null
}
