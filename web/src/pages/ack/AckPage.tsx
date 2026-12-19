import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { served } from '@/lib/base'
import { Link, useLocation } from '@/lib/router'
import { cn } from '@/lib/utils'
import { AuthFrame } from '@/pages/auth/frame'
import { WORDING, acknowledge, initialState, tokenFrom, type AckState } from './ack'

const TONE: Partial<Record<AckState, string>> = {
  acknowledged: 'border-success-border bg-success-subtle text-success-text',
  expired: 'border-warning-border bg-warning-subtle text-warning-text',
  invalid: 'border-destructive-border bg-destructive-subtle text-destructive-text',
  failed: 'border-destructive-border bg-destructive-subtle text-destructive-text',
}

export function AckPage() {
  const token = tokenFrom(useLocation().searchStr)
  const [state, setState] = useState<AckState>(() => initialState(token))
  const { title, detail } = WORDING[state]
  const tone = TONE[state]
  const askable = token !== null && (state === 'ready' || state === 'sending' || state === 'failed')

  const confirm = async () => {
    if (!token) return
    setState('sending')
    setState(await acknowledge(token, (url, init) => fetch(served(url), init)))
  }

  return (
    <AuthFrame title={title}>
      {tone ? (
        <p role="status" className={cn('m-0 rounded-md border px-3.5 py-3 text-body', tone)}>{detail}</p>
      ) : (
        <p className="m-0 text-body text-muted-foreground">{detail}</p>
      )}
      {askable ? (
        <Button variant="primary" size="lg" className="w-full" loading={state === 'sending'} onClick={() => void confirm()}>
          Acknowledge the page
        </Button>
      ) : (
        <Button asChild variant="primary" size="lg" className="w-full">
          <Link to={state === 'acknowledged' ? '/' : '/oncall'}>Open FerrisTrace</Link>
        </Button>
      )}
    </AuthFrame>
  )
}
