// One-call parse: `parse`/`parseFromBuffer`/`parseAsync`/`parseBufferAsync`.
//
// The contract under test: one decode and one analysis, and each output
// is EXACTLY what the dedicated function returns for the same options --
// compared as `JSON.stringify` strings, so key order and every value
// count, not just deep equality.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

import * as sdk from '../index.js'

const __dirname = dirname(fileURLToPath(import.meta.url))
const REPO_ROOT = join(__dirname, '..', '..', '..')
const WVW = join(REPO_ROOT, 'fixtures', 'wvw-small.anon.zevtc')
const PVE = join(REPO_ROOT, 'fixtures', 'pve', 'golem-kitty-kill.anon.zevtc')

const OPT_SETS = [
  undefined,
  {},
  { modifiers: true },
  { replay: true, timeseries: true },
  { skillDamage: true, rotation: true, missiles: true },
  { everything: true },
]
const label = (f, o) => `${f.split('/').pop()} ${JSON.stringify(o)}`
const s = JSON.stringify

test('outputs:[native] equals parseFile, and parseFromBuffer equals parseBuffer', () => {
  for (const f of [WVW, PVE]) {
    const buf = readFileSync(f)
    for (const o of OPT_SETS) {
      const r = sdk.parse(f, { ...o, outputs: ['native'] })
      assert.deepEqual(Object.keys(r), ['native'], label(f, o))
      assert.equal(s(r.native), s(sdk.parseFile(f, o)), label(f, o))
      const rb = sdk.parseFromBuffer(buf, { ...o, outputs: ['native'] })
      assert.equal(s(rb.native), s(sdk.parseBuffer(buf, o)), `buffer ${label(f, o)}`)
    }
  }
})

test('outputs defaults to [native]', () => {
  const r = sdk.parse(PVE)
  assert.deepEqual(Object.keys(r), ['native'])
  assert.equal(s(r.native), s(sdk.parseFile(PVE)))
})

test('outputs:[ei] equals parseFileEi', () => {
  for (const f of [WVW, PVE]) {
    for (const o of OPT_SETS) {
      const r = sdk.parse(f, { ...o, outputs: ['ei'] })
      assert.deepEqual(Object.keys(r), ['ei'], label(f, o))
      assert.equal(s(r.ei), s(sdk.parseFileEi(f, o)), label(f, o))
    }
  }
})

test('both outputs from one analysis equal the two dedicated calls', () => {
  for (const f of [WVW, PVE]) {
    for (const o of OPT_SETS) {
      const r = sdk.parse(f, { ...o, outputs: ['ei', 'native'] })
      assert.deepEqual(Object.keys(r).sort(), ['ei', 'native'], label(f, o))
      assert.equal(s(r.native), s(sdk.parseFile(f, o)), `native ${label(f, o)}`)
      assert.equal(s(r.ei), s(sdk.parseFileEi(f, o)), `ei ${label(f, o)}`)
    }
  }
})

test('ei output matches the committed axibridge baseline digest', () => {
  const baseline = JSON.parse(readFileSync(join(__dirname, 'fixtures', 'ei-baseline.sha256.json'), 'utf8'))
  const { ei } = sdk.parse(WVW, { ...baseline.parseFileEiOpts, outputs: ['native', 'ei'] })
  const json = s(ei)
  assert.equal(json.length, baseline.jsonStringLength)
  assert.equal(createHash('sha256').update(json, 'utf8').digest('hex'), baseline.sha256)
})

test('blocks projects the native document', () => {
  const full = sdk.parseFile(WVW, { timeseries: true })
  const { native } = sdk.parse(WVW, {
    timeseries: true,
    blocks: ['blocks.damage', 'blocks.cc.taken_events', 'encounter'],
  })
  for (const k of ['axilog', 'encounter', 'entities', 'catalogs', 'coverage']) {
    assert.equal(s(native[k]), s(full[k]), `${k} always kept`)
  }
  assert.deepEqual(Object.keys(native.blocks).sort(), ['cc', 'damage'])
  assert.equal(s(native.blocks.damage), s(full.blocks.damage))
  assert.deepEqual(Object.keys(native.blocks.cc), ['taken_events'])
  assert.ok(Object.keys(full.blocks.cc.taken_events).length > 0, 'fixture has taken events')
  assert.equal(s(native.blocks.cc.taken_events), s(full.blocks.cc.taken_events))
})

test('blocks: [] keeps only the envelope; a valid but uncomputed path is absent', () => {
  const { native } = sdk.parse(PVE, { blocks: [] })
  assert.deepEqual(native.blocks, {})
  // taken_events rides `timeseries`, which is off here.
  const r = sdk.parse(WVW, { blocks: ['blocks.cc.taken_events', 'blocks.missiles'] })
  assert.equal(r.native.blocks.cc.taken_events, undefined)
  assert.equal(r.native.blocks.missiles, undefined)
  assert.equal(r.native.coverage.missiles, 'not_computed')
})

test('blocks with both outputs: ei is unaffected by the projection', () => {
  const r = sdk.parse(WVW, { modifiers: true, outputs: ['native', 'ei'], blocks: ['blocks.damage_mods'] })
  assert.equal(s(r.ei), s(sdk.parseFileEi(WVW, { modifiers: true })))
  assert.equal(s(r.native.blocks.damage_mods), s(sdk.parseFile(WVW, { modifiers: true }).blocks.damage_mods))
})

test('unknown block paths are errors naming the path', () => {
  for (const bad of ['blocks.nope', 'blocks.damage.nope', 'nope', 'blocks.damage.by_entity.1']) {
    assert.throws(() => sdk.parse(PVE, { blocks: ['blocks.damage', bad] }), (e) => {
      assert.match(e.message, new RegExp(`"${bad.replace(/\./g, '\\.')}"`))
      return true
    }, bad)
  }
  // Caught before the log is read: a missing file does not mask it.
  assert.throws(() => sdk.parse('/nonexistent.zevtc', { blocks: ['blocks.nope'] }), /"blocks\.nope"/)
})

test('bad outputs are errors', () => {
  assert.throws(() => sdk.parse(PVE, { outputs: ['html'] }), /unknown output "html"/)
  assert.throws(() => sdk.parse(PVE, { outputs: [] }), /outputs is empty/)
  assert.throws(() => sdk.parse(PVE, { outputs: ['ei'], blocks: ['blocks.damage'] }), /add 'native' to outputs/)
})

test('raw returns compact JSON Buffers equal to the object outputs', () => {
  for (const o of [{}, { everything: true }]) {
    const objs = sdk.parse(WVW, { ...o, outputs: ['native', 'ei'] })
    const raw = sdk.parse(WVW, { ...o, outputs: ['native', 'ei'], raw: true })
    for (const k of ['native', 'ei']) {
      assert.ok(Buffer.isBuffer(raw[k]), k)
      const text = raw[k].toString('utf8')
      assert.ok(!text.includes('\n'), `${k} is compact`)
      assert.deepStrictEqual(JSON.parse(text), objs[k], `${k} ${JSON.stringify(o)}`)
    }
  }
  const proj = sdk.parse(PVE, { blocks: ['blocks.damage'], raw: true })
  assert.deepStrictEqual(JSON.parse(proj.native), sdk.parse(PVE, { blocks: ['blocks.damage'] }).native)
  const fromBuf = sdk.parseFromBuffer(readFileSync(PVE), { raw: true })
  assert.deepStrictEqual(JSON.parse(fromBuf.native), sdk.parseBuffer(readFileSync(PVE)))
})

test('parseAsync / parseBufferAsync resolve to the sync results', async () => {
  const o = { everything: true, outputs: ['native', 'ei'] }
  const sync = sdk.parse(WVW, o)
  const [a, b, raw] = await Promise.all([
    sdk.parseAsync(WVW, o),
    sdk.parseBufferAsync(readFileSync(WVW), o),
    sdk.parseAsync(WVW, { ...o, raw: true }),
  ])
  assert.equal(s(a.native), s(sync.native))
  assert.equal(s(a.ei), s(sync.ei))
  assert.equal(s(b.ei), s(sync.ei))
  assert.equal(s(b.native), s(sdk.parseFromBuffer(readFileSync(WVW), o).native))
  assert.ok(Buffer.isBuffer(raw.native) && Buffer.isBuffer(raw.ei))
  assert.deepStrictEqual(JSON.parse(raw.ei), sync.ei)
})

test('parseAsync runs off the JS thread', async () => {
  let ticks = 0
  let done = false
  const spin = () => { if (!done) { ticks++; setImmediate(spin) } }
  setImmediate(spin)
  const p = sdk.parseAsync(WVW, { everything: true, outputs: ['native', 'ei'], raw: true })
  const r = await p
  done = true
  assert.ok(Buffer.isBuffer(r.native))
  // A synchronous call would leave the event loop no chance to turn.
  assert.ok(ticks > 10, `event loop turned only ${ticks} times during the parse`)
})

test('parseAsync rejects on option errors and on decode errors', async () => {
  await assert.rejects(sdk.parseAsync(PVE, { blocks: ['blocks.nope'] }), /"blocks\.nope"/)
  await assert.rejects(sdk.parseAsync('/nonexistent.zevtc'))
  await assert.rejects(sdk.parseBufferAsync(Buffer.from('not a log')))
})
