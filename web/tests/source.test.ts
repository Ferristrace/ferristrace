import assert from 'node:assert/strict'
import { after, describe, it } from 'node:test'
import { load, stop } from './harness.ts'

type Source = typeof import('../src/data/source')

const source = await load<Source>('data/source.ts')

after(stop)

describe('the address of a repository', () => {
  it('turns the ssh address a forge offers into the web one', () => {
    assert.equal(source.webUrlOf('git@github.com:acme/shop.git'), 'https://github.com/acme/shop.git')
    assert.equal(source.webUrlOf(' ssh://git@gitlab.acme.dev/shop/back/api.git '), 'https://gitlab.acme.dev/shop/back/api.git')
  })

  it('leaves a web address alone', () => {
    assert.equal(source.webUrlOf('https://github.com/acme/shop'), 'https://github.com/acme/shop')
    assert.equal(source.webUrlOf('http://git.acme.dev:8080/shop/api'), 'http://git.acme.dev:8080/shop/api')
    assert.equal(source.webUrlOf('https://me@github.com/acme/shop'), 'https://me@github.com/acme/shop')
  })

  it('recognises a forge by its host only', () => {
    assert.equal(source.forgeOf('https://github.com/acme/shop'), 'github')
    assert.equal(source.forgeOf('git@github.acme.dev:acme/shop.git'), 'github')
    assert.equal(source.forgeOf('https://gitlab.com/acme/shop'), 'gitlab')
    assert.equal(source.forgeOf('https://git.acme.dev/github/gitlab'), null)
    assert.equal(source.forgeOf('acme/shop'), null)
  })

  it('accepts one repository and says what is wrong with the rest', () => {
    assert.equal(source.repositoryProblem('github', 'https://github.com/acme/shop'), null)
    assert.equal(source.repositoryProblem('github', 'git@github.com:acme/shop.git'), null)
    assert.equal(source.repositoryProblem('gitlab', 'https://gitlab.com/acme/shop/back/api'), null)
    assert.match(source.repositoryProblem('github', '') ?? '', /address of the repository/)
    assert.match(source.repositoryProblem('github', 'ftp://github.com/acme/shop') ?? '', /https/)
    assert.match(source.repositoryProblem('github', 'https://token@github.com/acme/shop') ?? '', /no token/)
    assert.match(source.repositoryProblem('github', 'https://github.com/acme/shop?tab=code') ?? '', /stop after/)
    assert.match(source.repositoryProblem('github', 'https://github.com/acme/shop/tree/main') ?? '', /owner and the repository/)
    assert.match(source.repositoryProblem('gitlab', 'https://gitlab.com/acme') ?? '', /group and the project/)
  })

  it('shortens a kept address to its name', () => {
    assert.equal(source.repositoryName('https://gitlab.com/acme/back/api'), 'acme/back/api')
  })
})
