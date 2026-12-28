export const basePathOf = (baseURI: string): string => new URL(baseURI).pathname.replace(/\/+$/, '')

export const basePath = (): string => typeof document === 'undefined' ? '' : basePathOf(document.baseURI)

export const servedFrom = (base: string, path: string): string =>
  path.startsWith('/') && !path.startsWith('//') ? base + path : path

export const served = (path: string): string => servedFrom(basePath(), path)

export const appPathFrom = (base: string, pathname: string): string => {
  if (base === '') return pathname
  if (pathname === base) return '/'
  return pathname.startsWith(`${base}/`) ? pathname.slice(base.length) : pathname
}

export const appPath = (): string => appPathFrom(basePath(), window.location.pathname)

export const appRootFrom = (origin: string, base: string): string => `${origin}${base}/`

export const appRoot = (): string => appRootFrom(window.location.origin, basePath())
