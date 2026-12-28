import { test } from 'node:test'
import assert from 'node:assert/strict'
import { appPathFrom, appRootFrom, basePathOf, servedFrom } from '../src/lib/base.ts'

test('the base path is read from the base URI without a trailing slash', () => {
  assert.equal(basePathOf('https://h/'), '')
  assert.equal(basePathOf('https://h'), '')
  assert.equal(basePathOf('https://h/observability/'), '/observability')
  assert.equal(basePathOf('https://h/team/observability/'), '/team/observability')
  assert.equal(basePathOf('https://h:8080/observability/?x=1#y'), '/observability')
})

test('only paths of the app are prefixed', () => {
  assert.equal(servedFrom('', '/api/x'), '/api/x')
  assert.equal(servedFrom('/observability', '/api/x'), '/observability/api/x')
  assert.equal(servedFrom('/observability', '//evil'), '//evil')
  assert.equal(servedFrom('/observability', 'https://x'), 'https://x')
  assert.equal(servedFrom('', '//evil'), '//evil')
  assert.equal(servedFrom('', 'https://x'), 'https://x')
})

test('the base is stripped from the location path', () => {
  assert.equal(appPathFrom('/observability', '/observability/traces'), '/traces')
  assert.equal(appPathFrom('/observability', '/observability'), '/')
  assert.equal(appPathFrom('/observability', '/observability/'), '/')
  assert.equal(appPathFrom('/observability', '/observabilityx/traces'), '/observabilityx/traces')
  assert.equal(appPathFrom('/observability', '/other'), '/other')
  assert.equal(appPathFrom('', '/traces'), '/traces')
})

test('the app root is the origin and the base with a trailing slash', () => {
  assert.equal(appRootFrom('https://h', ''), 'https://h/')
  assert.equal(appRootFrom('https://h', '/observability'), 'https://h/observability/')
  assert.equal(appRootFrom('https://h:8080', '/team/observability'), 'https://h:8080/team/observability/')
})
