import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import type { SourceLink } from '../src/data/source'
import { createElement, html, load, stop } from './harness.ts'

type Frames = typeof import('../src/lib/frames')
type Shown = typeof import('../src/components/ft/StackTrace')

const frames = await load<Frames>('lib/frames.ts')
const shown = await load<Shown>('components/ft/StackTrace.tsx')

after(stop)

const COMMIT = '9d59409acf479dfa0df1aa568182e43e43df8bbe'

const linked = (part: Partial<SourceLink> = {}): SourceLink => ({
  service: null,
  forge: 'github',
  url: 'https://github.com/acme/shop',
  tag_prefix: 'v',
  runtime_root: '/app',
  source_root: '',
  ...part,
})

const ran = (version: string | null, revision: string | null = null) => ({ version, revision })

const hrefOf = (text: string, link: SourceLink = linked()) => frames.traced(text, link, ran('1.4.0'))[0].href

const opened = (path: string) => `https://github.com/acme/shop/blob/v1.4.0/${path}`

describe('a line of a stack trace', () => {
  const inApp: [string, string, string][] = [
    ['node', '    at charge (/app/src/psp/client.ts:88:13)', 'src/psp/client.ts#L88'],
    ['node, async', '    at async Shop.pay (/app/src/pay.ts:7:1)', 'src/pay.ts#L7'],
    ['node, no function', '    at /app/src/pay.ts:7:1', 'src/pay.ts#L7'],
    ['node, module', '    at file:///app/src/my%20shop/pay.mjs:7:1', 'src/my%20shop/pay.mjs#L7'],
    ['node, folder in parentheses', '    at Page (/app/src/(shop)/[id]/page.tsx:3:4)', 'src/(shop)/%5Bid%5D/page.tsx#L3'],
    ['python', '  File "/app/shop/pay.py", line 12, in charge', 'shop/pay.py#L12'],
    ['go', '\t/app/internal/pay/charge.go:42 +0x1d', 'internal/pay/charge.go#L42'],
    ['rust', '             at ./src/main.rs:4:5', 'src/main.rs#L4'],
    ['rust, absolute', '             at /app/src/main.rs:4:5', 'src/main.rs#L4'],
    ['rust, panic', "thread 'main' panicked at src/main.rs:4:5:", 'src/main.rs#L4'],
    ['ruby', "/app/app/models/pay.rb:12:in `charge'", 'app/models/pay.rb#L12'],
    ['ruby, caller', "\tfrom /app/lib/pay.rb:3:in 'Pay#run'", 'lib/pay.rb#L3'],
    ['php', '#0 /app/src/Pay.php(42): Shop\\Pay->charge(3)', 'src/Pay.php#L42'],
    ['dotnet', '   at Shop.Pay.Charge(Int32 id) in /app/src/Pay.cs:line 42', 'src/Pay.cs#L42'],
  ]
  for (const [name, text, path] of inApp) {
    it(`opens its file: ${name}`, () => assert.equal(hrefOf(text), opened(path)))
  }

  const notOurs: [string, string][] = [
    ['a message', 'Error: deadline exceeded after 12:30'],
    ['a node internal', '    at process.processTicks (node:internal/process/task_queues:95:5)'],
    ['a dependency', '    at Client.query (/app/node_modules/pg/lib/client.js:12:3)'],
    ['a python dependency', '  File "/app/.venv/lib/python3.12/site-packages/x.py", line 1, in y'],
    ['built output', '    at charge (/app/dist/pay.js:1:2)'],
    ['another folder', '  File "/usr/lib/python3.12/json/decoder.py", line 355, in decode'],
    ['a folder that only starts the same', '    at x (/application/pay.ts:1:2)'],
    ['a path that climbs out', '    at x (/app/../etc/pay.ts:1:2)'],
    ['the rust standard library', '             at /rustc/9fc6b431/library/std/src/panicking.rs:597:5'],
    ['a page of a browser', '    at charge (https://shop.acme.dev/app/pay.js:1:2)'],
    ['bundled code', '    at charge (webpack-internal:///./src/pay.ts:1:2)'],
    ['anonymous code', '    at eval (<anonymous>:1:2)'],
    ['code with no file', '    at charge (native:12)'],
    ['a java class', '\tat com.acme.shop.Pay.charge(Pay.java:42)'],
    ['a go module', '\tgithub.com/lib/pq/conn.go:42 +0x1d'],
    ['a very long line', `    at charge (/app/${'a'.repeat(600)}.ts:1:2)`],
  ]
  for (const [name, text] of notOurs) {
    it(`stays text: ${name}`, () => assert.equal(hrefOf(text), null))
  }
})

describe('the two folders of a link', () => {
  it('replace the folder the code runs from by the one of the repository', () => {
    const link = linked({ runtime_root: '/srv/api/', source_root: 'services/api' })
    assert.equal(hrefOf('    at x (/srv/api/src/pay.ts:1:2)', link), opened('services/api/src/pay.ts#L1'))
  })

  it('leave an absolute path alone when no folder is given', () => {
    const link = linked({ runtime_root: '' })
    assert.equal(hrefOf('    at x (/app/src/pay.ts:1:2)', link), null)
    assert.equal(hrefOf('    at x (src/pay.ts:1:2)', link), opened('src/pay.ts#L1'))
  })

  it('read windows paths', () => {
    const link = linked({ runtime_root: 'C:\\app' })
    assert.equal(hrefOf('    at x (c:\\app\\src\\pay.ts:1:2)', link), opened('src/pay.ts#L1'))
    assert.equal(hrefOf('    at file:///C:/app/src/pay.ts:1:2', link), opened('src/pay.ts#L1'))
  })

  it('read a package when the code is named by package', () => {
    const java = linked({ runtime_root: 'com/acme', source_root: 'src/main/java/com/acme' })
    assert.equal(hrefOf('\tat app//com.acme.shop.Pay$Line.<init>(Pay.java:42)', java), opened('src/main/java/com/acme/shop/Pay.java#L42'))
    assert.equal(hrefOf('\tat java.base/java.lang.Thread.run(Thread.java:833)', java), null)
    const go = linked({ runtime_root: 'github.com/acme/shop' })
    assert.equal(hrefOf('\tgithub.com/acme/shop/pay/charge.go:42 +0x1d', go), opened('pay/charge.go#L42'))
    assert.equal(hrefOf('\tnet/http/server.go:2122', go), null)
  })

  it('never guess a package when no folder is given', () => {
    const link = linked({ runtime_root: '' })
    assert.equal(hrefOf('\tat com.acme.shop.Pay.charge(Pay.java:42)', link), null)
    assert.equal(hrefOf('\tnet/http/server.go:2122', link), null)
  })
})

describe('the commit a frame opens at', () => {
  it('is the revision of the span, then a version that is a commit, then the tag', () => {
    assert.equal(frames.refOf(linked(), ran('1.4.0', COMMIT)), COMMIT)
    assert.equal(frames.refOf(linked(), ran(COMMIT)), COMMIT)
    assert.equal(frames.refOf(linked(), ran('9d59409')), '9d59409')
    assert.equal(frames.refOf(linked(), ran('1.4.0')), 'v1.4.0')
  })

  it('reads a date as a version and does not repeat the prefix', () => {
    assert.equal(frames.refOf(linked(), ran('20261228')), 'v20261228')
    assert.equal(frames.refOf(linked(), ran('v1.4.0')), 'v1.4.0')
    assert.equal(frames.refOf(linked({ tag_prefix: '' }), ran('1.4.0')), '1.4.0')
  })

  it('is unknown when the span says nothing, and no frame opens', () => {
    assert.equal(frames.refOf(linked(), ran(null)), null)
    assert.equal(frames.traced('    at /app/x.ts:1:2', linked(), ran(null))[0].href, null)
  })

  it('is escaped in the address', () => {
    assert.equal(frames.fileUrl(linked(), 'api/v1.0+b#2', 'a?b.ts', 3), 'https://github.com/acme/shop/blob/api/v1.0%2Bb%232/a%3Fb.ts#L3')
  })

  it('follows the shape of the forge', () => {
    const gitlab = linked({ forge: 'gitlab', url: 'https://git.acme.dev/back/api' })
    assert.equal(hrefOf('    at /app/x.ts:1:2', gitlab), 'https://git.acme.dev/back/api/-/blob/v1.4.0/x.ts#L1')
  })
})

describe('the link of a service', () => {
  it('is its own, else the one of the project', () => {
    const whole = linked()
    const api = linked({ service: 'api', url: 'https://github.com/acme/api' })
    assert.equal(frames.linkOf([whole, api], 'api'), api)
    assert.equal(frames.linkOf([whole, api], 'web'), whole)
    assert.equal(frames.linkOf([api], 'web'), null)
  })
})

describe('a shown stack trace', () => {
  const stack = 'Error: <b>no</b>\n    at charge (/app/pay.ts:88:13)\n    at eval (<anonymous>:1:2)\n'
  const plain = (markup: string) => markup.replace(/<\/?(?:pre|a)[^>]*>/g, '').replaceAll('&lt;', '<').replaceAll('&gt;', '>')

  it('keeps every character of the text and links the place only', () => {
    const lines = frames.traced(stack, linked(), ran('1.4.0'))
    const markup = html(createElement(shown.StackTrace, { lines }))
    assert.equal(plain(markup), stack)
    assert.equal(markup.match(/<a /g)?.length, 1)
    assert.match(markup, />\/app\/pay\.ts:88:13<\/a>\)/)
    assert.match(markup, /rel="noreferrer noopener"/)
  })

  it('holds no link without a repository', () => {
    const markup = html(createElement(shown.StackTrace, { lines: frames.traced(stack, null, ran('1.4.0')) }))
    assert.equal(plain(markup), stack)
    assert.doesNotMatch(markup, /<a /)
  })

  it('says where its frames open, or why they do not', () => {
    const told = (text: string, link: SourceLink | null, from = ran('1.4.0')) => shown.whereFramesOpen(frames.traced(text, link, from), link, from)
    assert.equal(told(stack, null), 'as the sdk sent it')
    assert.equal(told(stack, linked()), 'frames open acme/shop at v1.4.0')
    assert.equal(told(stack, linked(), ran('1.4.0', COMMIT)), 'frames open acme/shop at 9d59409acf47')
    assert.equal(told(stack, linked(), ran(null)), 'no link to acme/shop: the span names no version')
    assert.equal(told(stack, linked({ runtime_root: '/srv' })), 'no frame is in the linked folder of acme/shop')
  })
})
