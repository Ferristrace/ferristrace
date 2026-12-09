import { test } from 'node:test'
import assert from 'node:assert/strict'
import { byLatest, lastValue, ranked, stack, timesOf, topAndRest, type PodLine } from '../src/pages/podUsage.ts'

const line = (pod: string, values: (number | null)[]): PodLine => ({ pod, points: values.map((v, i) => [i * 10, v]) })

test('the latest value skips trailing gaps', () => {
  assert.equal(lastValue(line('a', [1, 4, null]).points), 4)
  assert.equal(lastValue(line('a', [null, null]).points), null)
})

test('pods rank by their latest value, largest first, silent pods last', () => {
  const lines = [line('small', [5, 1]), line('quiet', [null, null]), line('big', [1, 9]), line('mid', [3, 3])]
  assert.deepEqual(byLatest(lines).map((l) => l.pod), ['big', 'mid', 'small', 'quiet'])
})

test('pods past the top are summed into one others line', () => {
  const lines = [line('a', [10, 10]), line('b', [8, 8]), line('c', [1, null]), line('d', [2, 3])]
  const top = topAndRest(lines, 2)
  assert.deepEqual(top.map((l) => l.pod), ['a', 'b', '2 others'])
  assert.equal(top[2].others, true)
  assert.deepEqual(top[2].points, [[0, 3], [10, 3]])
})

test('no others line when it would hold a single pod', () => {
  const lines = [line('a', [3]), line('b', [2]), line('c', [1])]
  assert.deepEqual(topAndRest(lines, 2).map((l) => l.pod), ['a', 'b', 'c'])
})

test('layers stack on the one below and a gap adds nothing', () => {
  const lines = [line('a', [2, 2]), line('b', [1, null])]
  const layers = stack(lines, timesOf(lines))
  assert.deepEqual(layers[0].lower, [0, 0])
  assert.deepEqual(layers[0].upper, [2, 2])
  assert.deepEqual(layers[1].lower, [2, 2])
  assert.deepEqual(layers[1].upper, [3, 2])
})

test('table rows rank by value then name, unknown values last', () => {
  const rows = [{ n: 'b', v: 1 }, { n: 'x', v: null }, { n: 'a', v: 1 }, { n: 'c', v: 7 }]
  assert.deepEqual(ranked(rows, (r) => r.v, (r) => r.n).map((r) => r.n), ['c', 'a', 'b', 'x'])
})
