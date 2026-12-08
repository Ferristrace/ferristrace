import { ErrorResponse } from 'oidc-client-ts'

const REFUSALS = new Set(['invalid_grant', 'invalid_client', 'invalid_request', 'invalid_scope', 'unauthorized_client', 'unsupported_grant_type'])
const FIRST_RETRY_MS = 1_000
const LAST_RETRY_MS = 30_000

export const isRefusal = (error: unknown) => error instanceof ErrorResponse && REFUSALS.has(error.error ?? '')

export const retryDelay = (failures: number) => Math.min(FIRST_RETRY_MS * 2 ** (failures - 1), LAST_RETRY_MS)

type Held = { access_token: string; refresh_token?: string; expired?: boolean }

export const isOutdated = (sent: string | null, held: Held | null | undefined) =>
  Boolean(held?.refresh_token) && (held?.expired === true || held?.access_token !== sent)

type Seen = { loading: boolean; authenticated: boolean; renewable: boolean; signedOut: boolean; open: boolean }

export function sessionState({ loading, authenticated, renewable, signedOut, open }: Seen): 'loading' | 'ready' | 'renewing' | 'absent' {
  if (loading) return 'loading'
  if (authenticated || open) return 'ready'
  return renewable && !signedOut ? 'renewing' : 'absent'
}
