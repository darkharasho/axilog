// `.axlog` input must parse identically to the `.zevtc` it came from,
// apart from the additive `axilog.input_format` key.
import { test, before, after } from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createRequire } from 'node:module'

const require = createRequire(import.meta.url)
const { parseFile, parseBuffer, parseFileEi } = require('../index.js')

const ZEVTC = new URL('../../../fixtures/wvw-small.anon.zevtc', import.meta.url).pathname
const ROOT = new URL('../../../', import.meta.url).pathname
let dir, AXLOG

before(() => {
  dir = mkdtempSync(join(tmpdir(), 'axlog-'))
  AXLOG = join(dir, 'wvw-small.anon.axlog')
  // Converter is a tiny example in axilog-api (no Node-side converter exists).
  execFileSync('cargo', ['run', '-q', '-p', 'axilog-api', '--example', 'to_axlog', '--', ZEVTC, AXLOG], { cwd: ROOT })
})
after(() => rmSync(dir, { recursive: true, force: true }))

function strip(doc) {
  const d = structuredClone(doc)
  assert.equal(d.axilog.input_format, 'axlog')
  delete d.axilog.input_format
  delete d.axilog.generated_from // file names differ by design
  return d
}
function stripZ(doc) {
  const d = structuredClone(doc)
  assert.equal(d.axilog.input_format, undefined)
  delete d.axilog.generated_from
  return d
}

test('parseFile(.axlog) equals parseFile(.zevtc) except input_format', () => {
  assert.deepEqual(strip(parseFile(AXLOG)), stripZ(parseFile(ZEVTC)))
})

test('parseBuffer(.axlog) equals parseBuffer(.zevtc) except input_format', () => {
  assert.deepEqual(strip(parseBuffer(readFileSync(AXLOG))), stripZ(parseBuffer(readFileSync(ZEVTC))))
})

test('parseFileEi is identical for .axlog', () => {
  assert.deepEqual(parseFileEi(AXLOG), parseFileEi(ZEVTC))
})
