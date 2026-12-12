export type PushState = 'unsupported' | 'ios-not-installed' | 'not-configured' | 'blocked' | 'off' | 'on'

export type PushInputs = {
  supported: boolean
  ios: boolean
  standalone: boolean
  publicKey: string | null
  permission: 'default' | 'granted' | 'denied'
  subscribed: boolean
}

export function pushState(inputs: PushInputs): PushState {
  if (inputs.ios && !inputs.standalone) return 'ios-not-installed'
  if (!inputs.supported) return 'unsupported'
  if (!inputs.publicKey) return 'not-configured'
  if (inputs.permission === 'denied') return 'blocked'
  return inputs.subscribed ? 'on' : 'off'
}

export function keyBytes(encoded: string): Uint8Array<ArrayBuffer> {
  const plain = encoded.trim().replace(/=+$/, '').replace(/-/g, '+').replace(/_/g, '/')
  const raw = atob(plain.padEnd(plain.length + ((4 - (plain.length % 4)) % 4), '='))
  const bytes = new Uint8Array(raw.length)
  for (let at = 0; at < raw.length; at += 1) bytes[at] = raw.charCodeAt(at)
  return bytes
}

export function sameKey(held: ArrayBuffer | null, publicKey: string | null): boolean {
  if (!held || !publicKey) return false
  const expected = keyBytes(publicKey)
  const actual = new Uint8Array(held)
  return actual.length === expected.length && actual.every((byte, at) => byte === expected[at])
}

export function isIos(platform: string, touchPoints: number, agent: string): boolean {
  return /iPad|iPhone|iPod/.test(agent) || (platform === 'MacIntel' && touchPoints > 1)
}

export function notificationPath(path: unknown): string {
  if (typeof path !== 'string' || !path.startsWith('/') || path.startsWith('//') || path.includes('\\')) return '/'
  return path
}
