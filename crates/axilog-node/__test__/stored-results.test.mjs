// `parse`/`parseAsync` serve the RSLT section of an `.axlog` path. A hit and a
// miss return equal output by design, so this guards that serving keeps that
// equality (that a hit skips the analysis is proven in Rust, in axilog-api).
import { test, before, after } from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

import { parse, parseAsync } from '../index.js'

const __dirname = dirname(fileURLToPath(import.meta.url))
const REPO_ROOT = join(__dirname, '..', '..', '..')
const ZEVTC = join(REPO_ROOT, 'fixtures', 'wvw-small.anon.zevtc')

const OPTS = { replay: true, skillDamage: true, timeseries: true, rotation: true, modifiers: true }
const BLOCKS = [
  'blocks.replay',
  'blocks.damage',
  'blocks.series',
  'blocks.contribution',
  'blocks.boons',
  'blocks.conditions',
  'blocks.cc.taken_events',
  'blocks.focus',
]

let dirA, dirB, A, B, RENAMED

before(() => {
  dirA = mkdtempSync(join(tmpdir(), 'axilog-stored-a-'))
  dirB = mkdtempSync(join(tmpdir(), 'axilog-stored-b-'))
  A = join(dirA, 'wvw-small.anon.axlog')
  B = join(dirB, 'wvw-small.anon.axlog')
  RENAMED = join(dirA, 'renamed.axlog')
  const toAxlog = (out, ...extra) =>
    execFileSync('cargo', ['run', '-q', '-p', 'axilog-api', '--example', 'to_axlog', '--', ZEVTC, out, ...extra], {
      cwd: REPO_ROOT,
      stdio: 'inherit',
    })
  toAxlog(A, '--results')
  toAxlog(B)
  copyFileSync(A, RENAMED)
})

after(() => {
  for (const d of [dirA, dirB]) if (d) rmSync(d, { recursive: true, force: true })
})

const BOTH = { ...OPTS, outputs: ['ei', 'native'] }

test('raw + blocks + both outputs equals a fresh parse', () => {
  const o = { ...BOTH, blocks: BLOCKS, raw: true }
  const hit = parse(A, o)
  const fresh = parse(B, o)
  assert.ok(hit.ei.equals(fresh.ei))
  assert.ok(hit.native.equals(fresh.native))
})

test('object output equals a fresh parse', () => {
  assert.deepStrictEqual(parse(A, BOTH), parse(B, BOTH))
})

test('parseAsync equals parse', async () => {
  assert.deepStrictEqual(await parseAsync(A, BOTH), parse(A, BOTH))
})

test('other options parse fresh', () => {
  const o = { ...BOTH, timeseries: false }
  assert.deepStrictEqual(parse(A, o), parse(B, o))
})

test('a renamed copy is named by its own file', () => {
  const r = parse(RENAMED, BOTH)
  assert.equal(r.native.axilog.generated_from, 'renamed.axlog')
  r.native.axilog.generated_from = 'wvw-small.anon.axlog'
  assert.deepStrictEqual(r, parse(B, BOTH))
})
