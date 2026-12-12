import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import { createElement, html, load, stop } from './harness.ts'

type Form = typeof import('../src/pages/alerts/form')
type Bits = typeof import('../src/pages/alerts/bits')

const form = await load<Form>('pages/alerts/form.ts')
const bits = await load<Bits>('pages/alerts/bits.tsx')

after(stop)

const filled = (runbook: string) => ({ ...form.BLANK, name: 'Checkout errors', service: 'checkout', threshold: '5', runbook })

describe('the runbook of a rule', () => {
  it('is sent trimmed, and a blank one is sent as none', () => {
    const written = form.definitionFrom(filled('  Roll back checkout  '))
    const blank = form.definitionFrom(filled('  \n '))

    assert.ok('definition' in written && 'definition' in blank)
    assert.equal(written.definition.runbook, 'Roll back checkout')
    assert.equal(blank.definition.runbook, null)
  })

  it('is refused over 4000 bytes, counted in bytes', () => {
    const accents = form.definitionFrom(filled('é'.repeat(2_001)))

    assert.deepEqual(accents, { problem: 'The runbook holds at most 4000 bytes' })
  })

  it('reads back into the form', () => {
    const rule = { ...(form.definitionFrom(filled('Page payments')) as { definition: import('../src/data/alerts').RuleDefinition }).definition, id: 'r', silenced_until_ms: null, state: { status: 'ok', value: null, since_ms: 0, evaluated_ms: null, series: [] } } as import('../src/data/alerts').Rule

    assert.equal(form.formOf(rule).runbook, 'Page payments')
  })

  it('renders a bare link as a link and the rest as Markdown, never an unsafe link', () => {
    const link = html(createElement(bits.Runbook, { source: ' https://wiki.example.com/checkout ' }))
    const steps = html(createElement(bits.Runbook, { source: '1. Check **checkout**\n2. [Roll back](https://deploy.example.com)' }))
    const unsafe = html(createElement(bits.Runbook, { source: 'javascript:alert(1)' }))

    assert.match(link, /<a href="https:\/\/wiki\.example\.com\/checkout"/)
    assert.match(steps, /<strong>checkout<\/strong>/)
    assert.match(steps, /<a href="https:\/\/deploy\.example\.com"/)
    assert.doesNotMatch(unsafe, /<a /)
  })
})
