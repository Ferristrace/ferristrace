export type AckState = 'ready' | 'sending' | 'acknowledged' | 'expired' | 'invalid' | 'failed'

type Send = (url: string, init: RequestInit) => Promise<{ status: number }>

export const ACK_PATH = '/api/pages/ack'

export function tokenFrom(search: string): string | null {
  const token = new URLSearchParams(search).get('token')?.trim()
  return token ? token : null
}

export const initialState = (token: string | null): AckState => (token ? 'ready' : 'invalid')

export function stateOf(status: number): AckState {
  if (status === 204) return 'acknowledged'
  if (status === 410) return 'expired'
  if (status === 403 || status === 404) return 'invalid'
  return 'failed'
}

export async function acknowledge(token: string, send: Send): Promise<AckState> {
  try {
    const response = await send(ACK_PATH, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ token }),
      credentials: 'omit',
    })
    return stateOf(response.status)
  } catch {
    return 'failed'
  }
}

export const WORDING: Record<AckState, { title: string; detail: string }> = {
  ready: { title: 'Acknowledge this page', detail: 'Acknowledging tells the team you are on it and stops the escalation to the next person.' },
  sending: { title: 'Acknowledge this page', detail: 'Acknowledging tells the team you are on it and stops the escalation to the next person.' },
  acknowledged: { title: 'Page acknowledged', detail: 'The escalation is stopped. Nobody else will be paged for it.' },
  expired: { title: 'This link has expired', detail: 'Acknowledge links work for 24 hours. Open FerrisTrace to acknowledge the page from the on-call screen.' },
  invalid: { title: 'This link is not valid', detail: 'It may be incomplete or altered. Open FerrisTrace to acknowledge the page from the on-call screen.' },
  failed: { title: 'Could not reach FerrisTrace', detail: 'The page is not acknowledged yet. Check your connection and try again.' },
}
