import { UserManager, WebStorageStateStore, type User } from 'oidc-client-ts'
import { hasAuthParams } from 'react-oidc-context'
import { appPath } from '@/lib/base'
import { isOutdated, isRefusal, retryDelay } from './renewal'

export const RENEW_MARGIN_SECONDS = 60
const LOCK = 'ferristrace:session-renewal'
const LOOP_GUARD_KEY = 'ferristrace.reauthenticatedAt'
const LOOP_GUARD_MS = 30_000
const SIGNED_OUT_KEY = 'ferristrace.signedOut'
const PROVIDER_TIMEOUT_SECONDS = 10

export const UNREACHABLE = 'ferristrace:provider-unreachable'

let manager: UserManager | null = null

export function createUserManager(authority: string, clientId: string): UserManager {
  manager = new UserManager({
    authority,
    client_id: clientId,
    redirect_uri: `${window.location.origin}/`,
    post_logout_redirect_uri: `${window.location.origin}/`,
    response_type: 'code',
    scope: 'openid profile email',
    userStore: new WebStorageStateStore({ store: window.localStorage }),
    automaticSilentRenew: false,
    requestTimeoutInSeconds: PROVIDER_TIMEOUT_SECONDS,
    revokeTokensOnSignout: true,
  })
  return manager
}

export const userManager = () => manager

const now = () => Math.floor(Date.now() / 1000)

const secondsLeft = (user: User) => (user.expires_at === undefined ? 0 : user.expires_at - now())

const due = (user: User) => secondsLeft(user) <= RENEW_MARGIN_SECONDS

async function exclusively<T>(work: () => Promise<T>): Promise<T> {
  return navigator.locks ? navigator.locks.request(LOCK, work) : work()
}

async function renewStored(current: UserManager): Promise<User | null> {
  return exclusively(async () => {
    const stored = await current.getUser()
    if (!stored) return null
    if (!due(stored)) {
      await current.events.load(stored)
      return stored
    }
    return stored.refresh_token ? current.signinSilent() : null
  })
}

let failures = 0
let retryAt = 0

async function renew(current: UserManager): Promise<User | null> {
  try {
    const user = await renewStored(current)
    failures = 0
    retryAt = 0
    if (!user) void reauthenticate()
    return user
  } catch (error) {
    if (isRefusal(error)) {
      void reauthenticate()
      return null
    }
    failures += 1
    retryAt = Date.now() + retryDelay(failures)
    window.dispatchEvent(new Event(UNREACHABLE))
    return null
  }
}

let reading: Promise<string | null> | null = null

async function readToken(current: UserManager): Promise<string | null> {
  const stored = await current.getUser()
  if (!stored) return null
  if (!due(stored) || !stored.refresh_token || Date.now() < retryAt) return stored.access_token
  return (await renew(current))?.access_token ?? stored.access_token
}

export function accessToken(): Promise<string | null> {
  if (!manager) return Promise.resolve(null)
  reading ??= readToken(manager).finally(() => {
    reading = null
  })
  return reading
}

export const sentOutdated = async (token: string | null) => isOutdated(token, await manager?.getUser())

export function keepFresh(): () => void {
  const current = manager
  if (!current) return () => undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  let stopped = false

  const refreshIn = (delay: number) => {
    clearTimeout(timer)
    timer = setTimeout(() => void renew(current), Math.max(0, delay))
  }

  const plan = async () => {
    clearTimeout(timer)
    const user = await current.getUser()
    if (stopped || !user) return
    refreshIn((secondsLeft(user) - RENEW_MARGIN_SECONDS) * 1000)
  }

  const check = async () => {
    const user = await current.getUser()
    if (stopped || !user) return
    if (due(user)) void renew(current)
    else void plan()
  }

  const onVisible = () => {
    if (document.visibilityState === 'visible') void check()
  }

  const retry = () => refreshIn(retryAt - Date.now())
  const onOnline = () => void check()
  const unloaded = () => clearTimeout(timer)
  current.events.addUserLoaded(plan)
  current.events.addUserUnloaded(unloaded)
  document.addEventListener('visibilitychange', onVisible)
  window.addEventListener('focus', onVisible)
  window.addEventListener('online', onOnline)
  window.addEventListener(UNREACHABLE, retry)
  if (!hasAuthParams()) void check()

  return () => {
    stopped = true
    clearTimeout(timer)
    current.events.removeUserLoaded(plan)
    current.events.removeUserUnloaded(unloaded)
    document.removeEventListener('visibilitychange', onVisible)
    window.removeEventListener('focus', onVisible)
    window.removeEventListener('online', onOnline)
    window.removeEventListener(UNREACHABLE, retry)
  }
}

export const safeTarget = (target: unknown) =>
  typeof target === 'string' && target.startsWith('/') && !target.startsWith('//') ? target : '/'

export const here = () => `${appPath()}${window.location.search}${window.location.hash}`

export const isPublicPath = (path: string) => path.startsWith('/status/')

export const STALLED = 'ferristrace:sign-in-stalled'

export const signedOut = () => window.sessionStorage.getItem(SIGNED_OUT_KEY) !== null

export async function signIn(target: string): Promise<void> {
  window.sessionStorage.removeItem(SIGNED_OUT_KEY)
  window.sessionStorage.setItem(LOOP_GUARD_KEY, String(Date.now()))
  await manager?.signinRedirect({ state: safeTarget(target) })
}

let leaving: Promise<void> | null = null

export function reauthenticate(target: string = here()): Promise<void> {
  leaving ??= toSignIn(target).finally(() => {
    leaving = null
  })
  return leaving
}

async function toSignIn(target: string): Promise<void> {
  const current = manager
  if (!current || isPublicPath(appPath()) || signedOut()) return
  const last = Number(window.sessionStorage.getItem(LOOP_GUARD_KEY))
  await current.removeUser()
  if (Number.isFinite(last) && Date.now() - last < LOOP_GUARD_MS) {
    window.dispatchEvent(new Event(STALLED))
    return
  }
  await signIn(target)
}

export async function leave(): Promise<void> {
  const current = manager
  if (!current) return
  window.sessionStorage.removeItem(LOOP_GUARD_KEY)
  window.sessionStorage.setItem(SIGNED_OUT_KEY, '1')
  try {
    await current.signoutRedirect()
  } catch {
    await current.removeUser()
  }
}
