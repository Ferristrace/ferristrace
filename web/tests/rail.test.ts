import assert from 'node:assert/strict'
import { after, describe, test } from 'node:test'
import { load, stop } from './harness.ts'

const saved = new Map<string, string>()
const storage = (broken: boolean) => ({
  getItem: (key: string) => saved.get(key) ?? null,
  setItem: (key: string, value: string) => {
    if (broken) throw new Error('storage is full')
    saved.set(key, value)
  },
})
const use = (broken: boolean) => Object.defineProperty(globalThis, 'localStorage', { value: storage(broken), configurable: true })

use(false)
const rail = await import('../src/lib/rail.ts')

type Nav = typeof import('../src/components/layout/nav')
const nav = await load<Nav>('components/layout/nav.ts')

after(stop)

describe('the rail', () => {
  test('should remember that it was closed, and then opened again', () => {
    rail.setRailOpen(false)
    assert.equal(saved.get(rail.RAIL_KEY), '0')
    rail.toggleRail()
    assert.equal(saved.get(rail.RAIL_KEY), '1')
  })

  test('should still toggle when the browser refuses to store anything', () => {
    use(true)
    assert.doesNotThrow(() => rail.setRailOpen(true))
  })
})

describe('a section of the rail', () => {
  test('should be unfolded when the page is in it and nobody folded it', () => {
    assert.equal(nav.isExpanded({}, 'incidents', 'incidents'), true)
    assert.equal(nav.isExpanded({}, 'services', 'incidents'), false)
  })

  test('should follow what the person chose over where the page is', () => {
    assert.equal(nav.isExpanded({ incidents: false }, 'incidents', 'incidents'), false)
    assert.equal(nav.isExpanded({ services: true }, 'services', 'incidents'), true)
  })

  test('should count only the pages that ask for attention', () => {
    const incidents = nav.AXES.find((axis) => axis.key === 'incidents')!
    assert.equal(nav.attentionOf(incidents, { '/incidents': 1, '/issues': 3, '/incidents/insights': 9 }), 4)
  })

  test('should mark only the deepest page that holds the current path', () => {
    const page = (pathname: string) => nav.currentTab(nav.ALL_NAV, pathname)?.label
    assert.equal(page('/incidents/insights'), 'Insights')
    assert.equal(page('/incidents/42'), 'Incidents')
    assert.equal(page('/infra/kubernetes'), 'Kubernetes')
    assert.equal(page('/infra'), 'Overview')
    assert.equal(page('/ai'), 'AI')
  })
})
