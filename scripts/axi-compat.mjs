#!/usr/bin/env node
// Cross-repo compatibility check for axidps -> .axlog -> axilog -> AxiBridge.
//
// axidps embeds axilog (a git rev in its Cargo.toml) to write `.axlog` files with stored
// parse results; AxiBridge reads them through the `@axiapps/axilog` npm package. Each repo
// pins axilog on its own, so they drift. This script reads both pins and compares what
// matters at each one:
//
//   - container: the `.axlog` container major version axidps writes must be the one
//     AxiBridge's axilog reads (`axlog-format`'s VERSION; only the major is checked on read).
//     A mismatch means AxiBridge cannot open new `.axlog` files: an ERROR.
//   - results: `RESULTS_VERSION` and `STORED_DEFAULT_OPTS` must match, or AxiBridge never
//     uses the results axidps stores and re-analyzes every fight. Slower, not wrong: DRIFT.
//   - fixture: AxiBridge's copy of the shared anonymized fixture must be byte-identical to
//     axilog's (`fixtures/wvw-small.anon.zevtc`): DRIFT.
//   - axidps's axilog crates must all use one rev: an ERROR.
//
// Every repo's CI runs this same file, fetched from axilog's main branch. By default each
// repo's pin is read from its GitHub main branch; pass a local checkout to check a branch:
//
//   node scripts/axi-compat.mjs [--axidps DIR] [--axibridge DIR] [--strict]
//   node scripts/axi-compat.mjs --history 8 --write-doc docs/COMPATIBILITY.md
//
// Exit 1 on an ERROR, or on DRIFT with --strict. Needs Node 18+ (global fetch); no deps.
// Set GITHUB_TOKEN to raise the GitHub API limit (used only by --history to list tags).

import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync, existsSync, appendFileSync } from 'node:fs';
import { join } from 'node:path';

const OWNER = 'darkharasho';
const args = process.argv.slice(2);
const opt = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const flag = (name) => args.includes(name);

const raw = async (repo, ref, path, binary = false) => {
  const url = `https://raw.githubusercontent.com/${OWNER}/${repo}/${ref}/${path}`;
  for (let attempt = 0; attempt < 3; attempt++) {
    const res = await fetch(url);
    if (res.status === 404) return null;
    if (res.ok) return binary ? Buffer.from(await res.arrayBuffer()) : res.text();
    await new Promise((r) => setTimeout(r, 1000 * (attempt + 1)));
  }
  throw new Error(`fetch failed: ${url}`);
};
const local = (dir, path, binary = false) => {
  const p = join(dir, path);
  return existsSync(p) ? readFileSync(p, binary ? undefined : 'utf8') : null;
};
const source = (repo, dir) => (path, binary) =>
  dir ? Promise.resolve(local(dir, path, binary)) : raw(repo, 'main', path, binary);

// ---- axilog facts at a ref (tag or commit) -------------------------------------------------

const factCache = new Map();
const axilogFacts = (ref) => {
  if (!factCache.has(ref)) factCache.set(ref, readAxilogFacts(ref));
  return factCache.get(ref);
};
const readAxilogFacts = async (ref) => {
  const [cargo, results, container] = await Promise.all([
    raw('axilog', ref, 'Cargo.toml'),
    raw('axilog', ref, 'crates/axilog-api/src/results.rs'),
    raw('axilog', ref, 'crates/axlog-format/src/container.rs'),
  ]);
  if (cargo == null) throw new Error(`axilog ref not found: ${ref}`);
  const version = cargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1] ?? null;
  const resultsVersion = results?.match(/pub const RESULTS_VERSION: u32 = (\d+);/)?.[1];
  const opts = results?.match(/pub const STORED_DEFAULT_OPTS: ParseOpts = ParseOpts \{([^}]*)\}/)?.[1];
  const cv = container?.match(/pub const VERSION: \(u16, u16\) = \((\d+),\s*(\d+)\);/);
  return {
    ref,
    version,
    results: resultsVersion != null ? Number(resultsVersion) : null,
    storedOpts: opts ? opts.replace(/\/\/[^\n]*/g, '').replace(/\s+/g, '') : null,
    container: cv ? [Number(cv[1]), Number(cv[2])] : null,
  };
};

// ---- pins ----------------------------------------------------------------------------------

/** axidps's axilog rev from crates/axidps-core/Cargo.toml text; null when it has none. */
const axidpsPin = (cargoToml) => {
  if (!cargoToml) return { rev: null, revs: [] };
  const revs = [...cargoToml.matchAll(/github\.com\/darkharasho\/axilog"\s*,\s*rev\s*=\s*"([0-9a-f]+)"/g)].map((m) => m[1]);
  return { rev: revs[0] ?? null, revs: [...new Set(revs)] };
};
/** AxiBridge's `@axiapps/axilog` version from package.json text; null when it has none. */
const axibridgePin = (packageJson) => {
  if (!packageJson) return null;
  const v = JSON.parse(packageJson).dependencies?.['@axiapps/axilog'];
  return v ? v.replace(/^[\^~=]/, '') : null;
};

// ---- checks --------------------------------------------------------------------------------

const findings = [];
const report = (level, what, detail) => findings.push({ level, what, detail });

const fmtContainer = (c) => (c ? `${c[0]}.${c[1]}` : '–');
const fmt = (v) => (v == null ? '–' : String(v));
const fmtResults = (r) => (r == null ? '–' : `v${r}`);

const current = async () => {
  const axidpsSrc = source('axidps', opt('--axidps'));
  const bridgeSrc = source('axibridge', opt('--axibridge'));
  const axilogSrc = source('axilog', opt('--axilog'));

  const dps = axidpsPin(await axidpsSrc('crates/axidps-core/Cargo.toml'));
  const bridgeVersion = axibridgePin(await bridgeSrc('package.json'));
  if (dps.revs.length > 1) report('ERROR', 'axidps pins', `its axilog crates use ${dps.revs.length} different revs: ${dps.revs.join(', ')}`);
  if (!dps.rev) report('ERROR', 'axidps pin', 'no axilog rev found in crates/axidps-core/Cargo.toml');
  if (!bridgeVersion) report('ERROR', 'AxiBridge pin', 'no @axiapps/axilog dependency in package.json');

  const writer = dps.rev ? await axilogFacts(dps.rev) : null;
  const reader = bridgeVersion ? await axilogFacts(`v${bridgeVersion}`) : null;
  const latest = await (async () => {
    const cargo = await axilogSrc('Cargo.toml');
    const v = cargo?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
    return v ?? null;
  })();

  if (writer && reader) {
    if (!writer.container || !reader.container) {
      report('ERROR', '.axlog container', 'one side has no axlog-format crate');
    } else if (writer.container[0] !== reader.container[0]) {
      report('ERROR', '.axlog container', `axidps writes major ${writer.container[0]}, AxiBridge reads major ${reader.container[0]}: AxiBridge cannot open new .axlog files`);
    }
    if (writer.results !== reader.results) {
      report('DRIFT', 'stored results', `axidps stores results v${fmt(writer.results)} (axilog ${writer.version}), AxiBridge expects v${fmt(reader.results)} (axilog ${reader.version}): AxiBridge re-analyzes every fight instead of using them. Move axidps's axilog pin to v${reader.version}.`);
    } else if (writer.storedOpts !== reader.storedOpts) {
      report('DRIFT', 'stored options', `STORED_DEFAULT_OPTS differ between axilog ${writer.version} and ${reader.version}: stored results are never served`);
    }
  }

  const ours = await axilogSrc('fixtures/wvw-small.anon.zevtc', true);
  const theirs = await bridgeSrc('test-fixtures/axilog/wvw-small.anon.zevtc', true);
  const sha = (b) => (b ? createHash('sha256').update(b).digest('hex') : null);
  if (!ours || !theirs) report('DRIFT', 'shared fixture', `missing in ${!ours ? 'axilog' : 'AxiBridge'}`);
  else if (sha(ours) !== sha(theirs)) report('DRIFT', 'shared fixture', "AxiBridge's test-fixtures/axilog/wvw-small.anon.zevtc differs from axilog's fixtures/wvw-small.anon.zevtc");

  const lines = [
    '| | axilog | .axlog container | stored results |',
    '|---|---|---|---|',
    `| axidps writes with | ${writer ? `${writer.version} (\`${dps.rev.slice(0, 7)}\`)` : '–'} | ${fmtContainer(writer?.container)} | ${fmtResults(writer?.results)} |`,
    `| AxiBridge reads with | ${reader ? reader.version : '–'} | ${fmtContainer(reader?.container)} | ${fmtResults(reader?.results)} |`,
    `| axilog main | ${fmt(latest)} | | |`,
  ];
  return lines.join('\n');
};

// ---- history -------------------------------------------------------------------------------

const tags = async (repo, n) => {
  const headers = { Accept: 'application/vnd.github+json' };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const res = await fetch(`https://api.github.com/repos/${OWNER}/${repo}/tags?per_page=100`, { headers });
  if (!res.ok) throw new Error(`listing ${repo} tags: HTTP ${res.status}`);
  const semver = (t) => t.replace(/^v/, '').split('.').map(Number);
  return (await res.json())
    .map((t) => t.name)
    .filter((t) => /^v\d+\.\d+\.\d+$/.test(t))
    .sort((a, b) => {
      const [x, y] = [semver(a), semver(b)];
      return y[0] - x[0] || y[1] - x[1] || y[2] - x[2];
    })
    .slice(0, n);
};

const history = async (n) => {
  const out = [];
  out.push('### axidps releases', '', '| axidps | axilog | .axlog container | stored results |', '|---|---|---|---|');
  for (const t of await tags('axidps', n)) {
    const pin = axidpsPin(await raw('axidps', t, 'crates/axidps-core/Cargo.toml'));
    const f = pin.rev ? await axilogFacts(pin.rev) : null;
    out.push(f ? `| ${t} | ${f.version} | ${fmtContainer(f.container)} | ${fmtResults(f.results)} |` : `| ${t} | – | no .axlog | – |`);
  }
  out.push('', '### AxiBridge releases', '', '| AxiBridge | axilog | .axlog container | stored results |', '|---|---|---|---|');
  for (const t of await tags('axibridge', n)) {
    const v = axibridgePin(await raw('axibridge', t, 'package.json'));
    const f = v ? await axilogFacts(`v${v}`).catch(() => null) : null;
    out.push(f ? `| ${t} | ${f.version} | ${fmtContainer(f.container)} | ${fmtResults(f.results)} |` : `| ${t} | ${fmt(v)} | – | – |`);
  }
  out.push('', '### axilog releases', '', '| axilog | .axlog container | stored results |', '|---|---|---|');
  for (const t of await tags('axilog', n)) {
    const f = await axilogFacts(t);
    out.push(`| ${t} | ${fmtContainer(f.container)} | ${fmtResults(f.results)} |`);
  }
  return out.join('\n');
};

// ---- main ----------------------------------------------------------------------------------

const main = async () => {
  const sections = ['## Current pins', '', await current()];
  if (findings.length) {
    sections.push('', ...findings.map((f) => `- **${f.level}** (${f.what}): ${f.detail}`));
  } else {
    sections.push('', 'All checks pass: AxiBridge can open the `.axlog` files axidps writes and uses their stored results.');
  }
  const n = Number(opt('--history') ?? 0);
  if (n > 0) sections.push('', `## Last ${n} releases`, '', await history(n));
  const text = sections.join('\n');

  const doc = opt('--write-doc');
  if (doc) {
    const begin = '<!-- axi-compat:begin -->';
    const end = '<!-- axi-compat:end -->';
    const body = readFileSync(doc, 'utf8');
    const a = body.indexOf(begin);
    const b = body.indexOf(end);
    if (a < 0 || b < a) throw new Error(`${doc} has no ${begin} ... ${end} markers`);
    writeFileSync(doc, `${body.slice(0, a + begin.length)}\n${text}\n${body.slice(b)}`);
  }
  console.log(text);

  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`);
  if (process.env.GITHUB_ACTIONS) {
    for (const f of findings) {
      const kind = f.level === 'ERROR' || flag('--strict') ? 'error' : 'warning';
      console.log(`::${kind} title=axi-compat: ${f.what}::${f.detail}`);
    }
  }
  const failed = findings.some((f) => f.level === 'ERROR' || (flag('--strict') && f.level === 'DRIFT'));
  process.exit(failed ? 1 : 0);
};

main().catch((e) => {
  console.error(`axi-compat: ${e.message}`);
  process.exit(2);
});
