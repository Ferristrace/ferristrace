import { noteResponse } from '@/lib/offline'
import { served } from '@/lib/base'
import { accessToken, sentOutdated } from './oidc'

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly body: string,
    readonly outdated = false,
  ) {
    super(`the server answered ${status}`)
    this.name = 'ApiError'
  }
}

export const isUnauthorized = (error: unknown) => error instanceof ApiError && error.status === 401 && !error.outdated

export const wasOutdated = (error: unknown) => error instanceof ApiError && error.outdated

export const replayOutdated = (failures: number, error: unknown) => failures === 0 && wasOutdated(error)

export const because = (error: unknown, otherwise: string) =>
  error instanceof ApiError && error.body.length > 0 ? error.body : otherwise

async function send(path: string, init: RequestInit): Promise<Response> {
  const headers = new Headers(init.headers)
  const token = await accessToken()
  if (token) headers.set('authorization', `Bearer ${token}`)
  const response = await fetch(served(path), { ...init, credentials: 'omit', headers })
  noteResponse(response)
  if (!response.ok) {
    const outdated = response.status === 401 && (await sentOutdated(token))
    throw new ApiError(response.status, (await response.text()).trim(), outdated)
  }
  return response
}

export const get = (path: string) => send(path, { method: 'GET' })

const carrying = (method: string) => (path: string, body?: unknown) =>
  send(path, {
    method,
    headers: body === undefined ? {} : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })

export const post = carrying('POST')

export const offer = (path: string, body: Blob) => send(path, { method: 'POST', body })
export const patch = carrying('PATCH')
export const put = carrying('PUT')
export const del = carrying('DELETE')

export async function json<T>(response: Response): Promise<T> {
  if (!response.headers.get('content-type')?.includes('json')) {
    throw new ApiError(response.status, 'the server answered a page rather than data, so it is older than this application and does not serve this path yet')
  }
  return (await response.json()) as T
}
