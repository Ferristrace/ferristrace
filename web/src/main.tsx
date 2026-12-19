import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { MutationCache, QueryCache, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { RouterProvider } from '@tanstack/react-router'
import { useEffect, useState } from 'react'
import { AuthProvider, useAuth } from 'react-oidc-context'
import { Toaster } from 'sonner'
import { accountQuery, methodsQuery } from '@/auth/api'
import { isUnauthorized, replayOutdated, wasOutdated } from '@/auth/client'
import { STALLED, UNREACHABLE, createUserManager, isPublicPath, keepFresh, reauthenticate, safeTarget, signedOut, userManager } from '@/auth/oidc'
import { sessionState } from '@/auth/renewal'
import { appPath, served } from '@/lib/base'
import { reconcileDevice } from '@/data/push'
import { ProviderUnreachable, SignedOut, SignInStalled, SignInUnavailable } from '@/pages/auth/SignInTrouble'
import { ScopeProvider } from '@/lib/scope'
import { ThemeProvider, useTheme } from '@/lib/theme'
import { createAppRouter } from './routes'
import './styles/globals.css'

async function reloadOutdated() {
  const user = await userManager()?.getUser()
  if (!user || user.expired) return
  const accountMissing = wasOutdated(queryClient.getQueryState(accountQuery.queryKey)?.error)
  await queryClient.refetchQueries({ type: 'active', predicate: (query) => wasOutdated(query.state.error) }, { cancelRefetch: false })
  if (accountMissing) await router.invalidate()
}

function toProvider(error: unknown) {
  if (wasOutdated(error)) void reloadOutdated()
  if (isUnauthorized(error)) void reauthenticate(router.state.location.href)
}

const queryClient = new QueryClient({
  queryCache: new QueryCache({ onError: toProvider }),
  mutationCache: new MutationCache({ onError: toProvider }),
  defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false }, mutations: { retry: replayOutdated } },
})

const router = createAppRouter(queryClient)

function ThemedToaster() {
  const { dark } = useTheme()
  return <Toaster theme={dark ? 'dark' : 'light'} position="bottom-right" toastOptions={{ className: 'text-control' }} />
}

function Session({ children }: { children: React.ReactNode }) {
  const { isLoading, isAuthenticated, user, error } = useAuth()
  const [stalled, setStalled] = useState(false)
  const [unreachable, setUnreachable] = useState(false)
  const open = isPublicPath(appPath())
  const state = sessionState({
    loading: isLoading,
    authenticated: isAuthenticated,
    renewable: Boolean(user?.refresh_token),
    signedOut: signedOut(),
    open,
  })
  useEffect(() => {
    const stall = () => setStalled(true)
    const wait = () => setUnreachable(true)
    window.addEventListener(STALLED, stall)
    window.addEventListener(UNREACHABLE, wait)
    return () => {
      window.removeEventListener(STALLED, stall)
      window.removeEventListener(UNREACHABLE, wait)
    }
  }, [])
  useEffect(() => setUnreachable(false), [user?.access_token])
  useEffect(() => keepFresh(), [])
  useEffect(() => {
    if (state === 'ready' && user) void reconcileDevice().catch(() => undefined)
  }, [state, user?.profile.sub])
  useEffect(() => {
    if (state === 'absent') void reauthenticate()
  }, [state])
  if (state === 'absent' && signedOut()) return <SignedOut />
  if (stalled || (error && !open)) return <SignInStalled />
  if (state === 'renewing' && unreachable) return <ProviderUnreachable />
  return state === 'ready' ? children : null
}

function App() {
  return (
    <ThemeProvider>
      <ScopeProvider>
        <QueryClientProvider client={queryClient}>
          <RouterProvider router={router} />
          <ThemedToaster />
        </QueryClientProvider>
      </ScopeProvider>
    </ThemeProvider>
  )
}

async function start() {
  const methods = await queryClient.fetchQuery(methodsQuery)
  const root = createRoot(document.getElementById('root')!)
  if (!methods.oidc || !methods.issuer || !methods.client_id) {
    root.render(<StrictMode>{isPublicPath(appPath()) ? <App /> : <SignInUnavailable />}</StrictMode>)
    return
  }
  const manager = createUserManager(methods.issuer, methods.client_id)
  manager.events.addUserLoaded(() => void reloadOutdated())
  root.render(
    <StrictMode>
      <AuthProvider
        userManager={manager}
        onSigninCallback={(user) => router.history.replace(served(safeTarget(user?.state)))}
      >
        <Session>
          <App />
        </Session>
      </AuthProvider>
    </StrictMode>,
  )
}

void start()

if (import.meta.env.PROD && 'serviceWorker' in navigator) {
  window.addEventListener('load', () => {
    void navigator.serviceWorker.register(served('/sw.js')).catch(() => undefined)
  })
}
