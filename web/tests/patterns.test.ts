import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import { load, stop } from './harness.ts'

type PatternsModule = typeof import('../src/data/patterns')

const patterns = await load<PatternsModule>('data/patterns.ts')

after(stop)

describe('splitting a template', () => {
  it('returns one literal piece when nothing varies', () => {
    assert.deepEqual(patterns.pieces('connection closed'), [{ text: 'connection closed', mask: false }])
  })

  it('returns nothing for an empty template', () => {
    assert.deepEqual(patterns.pieces(''), [])
  })

  it('separates the four masks from the text around them', () => {
    assert.deepEqual(patterns.pieces('user <uuid> from <ip> took <n> ms, tag <hex>'), [
      { text: 'user ', mask: false },
      { text: '<uuid>', mask: true },
      { text: ' from ', mask: false },
      { text: '<ip>', mask: true },
      { text: ' took ', mask: false },
      { text: '<n>', mask: true },
      { text: ' ms, tag ', mask: false },
      { text: '<hex>', mask: true },
    ])
  })

  it('keeps masks that touch each other or sit at the edges', () => {
    assert.deepEqual(patterns.pieces('<n><n> done'), [
      { text: '<n>', mask: true },
      { text: '<n>', mask: true },
      { text: ' done', mask: false },
    ])
  })

  it('leaves unknown angle brackets as text', () => {
    assert.deepEqual(patterns.pieces('got <html> and <n>'), [
      { text: 'got <html> and ', mask: false },
      { text: '<n>', mask: true },
    ])
  })
})

describe('the literal of a template', () => {
  it('takes the longest literal piece, trimmed', () => {
    assert.equal(patterns.literalOf('GET <n> /api/orders failed for <uuid>'), '/api/orders failed for')
  })

  it('is the whole text when nothing varies', () => {
    assert.equal(patterns.literalOf('  connection closed '), 'connection closed')
  })

  it('is null when every piece is too short', () => {
    assert.equal(patterns.literalOf('<n> ms <ip>'), null)
  })

  it('is null for a template made only of masks', () => {
    assert.equal(patterns.literalOf('<uuid>'), null)
  })

  it('accepts exactly three characters', () => {
    assert.equal(patterns.literalOf('<n> abc <n>'), 'abc')
  })

  it('counts the trimmed length, not the padded one', () => {
    assert.equal(patterns.literalOf('<n>  ab  <n>'), null)
  })
})
