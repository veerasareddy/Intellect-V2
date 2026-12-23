#!/usr/bin/env node
// Intellect V2 — specification checker.
//
// The spec is the contract the engine is built against, so it is tested like code.
// This script has no dependencies. Run from the repo root:  node scripts/check-spec.mjs
// Exit code 0 = all checks pass, 1 = at least one failure (each failure is printed).
// A passing check proves the documents are consistent. It proves nothing about the system.

import { readFileSync, readdirSync, existsSync, statSync } from 'node:fs';
import { basename, dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(fileURLToPath(new URL('.', import.meta.url)), '..');
const SPEC = join(ROOT, 'docs/spec');
const ADR = join(ROOT, 'docs/adr');
const failures = [];
const stats = {};

const fail = (file, line, msg) => failures.push(`${file}${line ? `:${line}` : ''}  ${msg}`);
const rel = (p) => relative(ROOT, p).split('\\').join('/');

function walk(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    return statSync(p).isDirectory() ? walk(p) : p.endsWith('.md') ? [p] : [];
  });
}

// ── 1. Files: every spec number exists once; ADRs are numbered without gaps and indexed ──
// Spec files are found by number, so a file may move between folders without breaking a citation.
const SPEC_NUMBERS = [
  '00', '01', '02', '03', '04', '05', '06', '07', '08', '09', '10', '11', '12', '13', '14', '15',
  '16', '17', '17b', '18', '19', '20', '21', '25', '26', '27', '28', '30', '31', '32', '33',
];
const RETIRED_NUMBERS = ['22', '23', '24', '29'];
const specFiles = walk(SPEC);
const byNumber = new Map();
for (const p of specFiles) {
  const m = basename(p).match(/^(\d{2}b?)-[a-z0-9-]+\.md$/);
  if (!m) { fail(rel(p), 0, 'spec file name must be NN-name.md'); continue; }
  if (RETIRED_NUMBERS.includes(m[1])) fail(rel(p), 0, `spec number ${m[1]} is retired (00-index)`);
  if (byNumber.has(m[1])) fail(rel(p), 0, `spec number ${m[1]} is used twice (also ${rel(byNumber.get(m[1]))})`);
  else byNumber.set(m[1], p);
}
for (const n of SPEC_NUMBERS) if (!byNumber.has(n)) fail('docs/spec', 0, `missing spec file number ${n}`);
for (const n of byNumber.keys()) if (!SPEC_NUMBERS.includes(n) && !RETIRED_NUMBERS.includes(n)) fail(rel(byNumber.get(n)), 0, `spec number ${n} is not in the checker's list`);

const adrFiles = walk(ADR).filter((p) => /^\d{4}-/.test(basename(p))).sort();
const adrIndex = existsSync(join(ADR, 'README.md')) ? readFileSync(join(ADR, 'README.md'), 'utf8') : '';
if (!adrIndex) fail('docs/adr/README.md', 0, 'missing ADR index');
adrFiles.forEach((p, i) => {
  const want = String(i + 1).padStart(4, '0');
  if (!basename(p).startsWith(`${want}-`)) fail(rel(p), 0, `ADR numbers must run without gaps (expected ${want})`);
  if (!/^\*\*Status:\*\*/m.test(readFileSync(p, 'utf8'))) fail(rel(p), 0, 'ADR has no **Status:** line');
  if (!adrIndex.includes(`(${basename(p)})`)) fail(rel(p), 0, 'ADR is not listed in docs/adr/README.md');
});
stats.specFiles = byNumber.size;
stats.adrs = adrFiles.length;

const files = [...specFiles, ...walk(ADR)];
const text = Object.fromEntries(files.map((p) => [p, readFileSync(p, 'utf8')]));
const lines = (p) => text[p].split('\n');
const specFile = (number) => byNumber.get(number) ?? join(SPEC, `${number}-missing.md`);
const inSpec = (p) => p.startsWith(SPEC);

// ── 2. Requirement IDs: defined once in 01, every reference resolves, retired ids stay retired ──
const REQ_DEF = /^- \*\*(REQ-[A-Z]+-\d{3})\*\*/;
const REQ_REF = /REQ-[A-Z]+-\d{3}/g;
const RETIRED_ROW = /^\|\s*RETIRED (REQ-[A-Z]+-\d{3})\s*\|/;
const defined = new Map();
const retired = new Map();
const reqFile = specFile('01');
if (text[reqFile]) {
  lines(reqFile).forEach((l, i) => {
    const r = l.match(RETIRED_ROW);
    if (r) {
      if (retired.has(r[1])) fail(rel(reqFile), i + 1, `${r[1]} is retired twice`);
      retired.set(r[1], i + 1);
      return;
    }
    const m = l.match(REQ_DEF);
    if (!m) return;
    if (defined.has(m[1])) fail(rel(reqFile), i + 1, `duplicate requirement ${m[1]} (first at line ${defined.get(m[1])})`);
    else defined.set(m[1], i + 1);
    if (!/\bSHALL\b/.test(l)) fail(rel(reqFile), i + 1, `${m[1]} is not written as a SHALL statement`);
  });
}
for (const [id, line] of retired) if (defined.has(id)) fail(rel(reqFile), line, `${id} is both defined and retired`);
stats.requirements = defined.size;
stats.retiredRequirements = retired.size;
let refCount = 0;
for (const p of files) {
  lines(p).forEach((l, i) => {
    const isRetiredRow = p === reqFile && RETIRED_ROW.test(l);
    for (const id of l.match(REQ_REF) ?? []) {
      refCount++;
      if (defined.has(id)) continue;
      // A retired id may appear in its own row of 01 §4 and in the decision records (history).
      if (retired.has(id)) {
        if (inSpec(p) && !isRetiredRow) fail(rel(p), i + 1, `references retired requirement ${id} (01 §4 names its replacement)`);
        continue;
      }
      fail(rel(p), i + 1, `references undefined requirement ${id}`);
    }
  });
}
stats.requirementReferences = refCount;

// ── 3. No placeholder words ─────────────────────────────────────────────────
const PLACEHOLDER = new RegExp(`\\b(${['TB' + 'D', 'TO' + 'DO', 'FIX' + 'ME', 'X' + 'XX'].join('|')})\\b`);
for (const p of files) lines(p).forEach((l, i) => { if (PLACEHOLDER.test(l)) fail(rel(p), i + 1, `placeholder word: ${l.trim().slice(0, 80)}`); });

// ── helpers for markdown tables ─────────────────────────────────────────────
// Returns [{header, headerLine, rows:[{cells, raw, line}]}] for every table in a file.
function tables(p) {
  const out = [];
  const ls = lines(p);
  for (let i = 0; i < ls.length; i++) {
    if (!ls[i].startsWith('|') || !ls[i + 1]?.match(/^\|\s*:?-{2,}/)) continue;
    const t = { header: cellsOf(ls[i]), headerLine: i + 1, rows: [] };
    let j = i + 2;
    while (j < ls.length && ls[j].startsWith('|')) { t.rows.push({ cells: cellsOf(ls[j]), raw: ls[j], line: j + 1 }); j++; }
    out.push(t);
    i = j;
  }
  return out;
}
function cellsOf(row) { return row.trim().replace(/^\||\|$/g, '').split('|').map((c) => c.trim()); }
const TEST_ID = /\bT-[A-Z0-9]+-\d{3}\b/g;

// ── 4. V1 lessons (L-NN) and kept V1 solutions (G-NN): each row maps to a requirement and a test ──
{
  const p = specFile('17b');
  if (text[p]) {
    for (const prefix of ['L', 'G']) {
      let n = 0;
      for (const t of tables(p)) for (const r of t.rows) {
        if (!new RegExp(`^${prefix}-\\d{2}$`).test(r.cells[0])) continue;
        n++;
        if (!r.raw.match(REQ_REF)) fail(rel(p), r.line, `${r.cells[0]} has no requirement ID`);
        if (!r.raw.match(TEST_ID)) fail(rel(p), r.line, `${r.cells[0]} has no test ID`);
      }
      if (n === 0) fail(rel(p), 0, `no ${prefix}-NN rows found`);
      stats[prefix === 'L' ? 'v1Lessons' : 'v1Kept'] = n;
    }
  }
}

// ── 5. Latency honesty: a signal→fill time is a measurement, never a promise ──
const SIGNAL_FILL = /signal\s*(→|->|-to-|\bto\b)\s*fill/i;
for (const p of specFiles) lines(p).forEach((l, i) => {
  if (SIGNAL_FILL.test(l) && !/measured/i.test(l)) fail(rel(p), i + 1, 'signal→fill is named without saying it is measured');
});

// ── 6. State machines: every FSM section has a transition table, every row a test ID
{
  const p = specFile('08');
  if (text[p]) {
    const ls = lines(p);
    const sections = [];
    ls.forEach((l, i) => { if (/^### /.test(l)) sections.push({ title: l, start: i }); });
    sections.forEach((s, k) => { s.end = k + 1 < sections.length ? sections[k + 1].start : ls.length; });
    const allTables = tables(p);
    const seen = new Map();
    let transitions = 0;
    for (const s of sections) {
      const own = allTables.filter((t) => t.headerLine - 1 > s.start && t.headerLine - 1 < s.end && t.header.some((h) => /^test$/i.test(h)));
      if (own.length === 0) { fail(rel(p), s.start + 1, `FSM section has no transition table with a Test column: ${s.title}`); continue; }
      for (const t of own) for (const r of t.rows) {
        transitions++;
        const ids = r.raw.match(/\bT-FSM-\d{3}\b/g) ?? [];
        if (ids.length !== 1) fail(rel(p), r.line, `transition row needs exactly one T-FSM id (found ${ids.length})`);
        for (const id of ids) { if (seen.has(id)) fail(rel(p), r.line, `duplicate ${id} (also line ${seen.get(id)})`); else seen.set(id, r.line); }
      }
    }
    stats.stateMachines = sections.length;
    stats.transitions = transitions;
  }
}

// ── 7. UI contract: one operation per row, one owner, one responsibility, one contract test
{
  const p = specFile('19');
  if (text[p]) {
    const seenOp = new Map(); const seenT = new Map();
    let n = 0;
    for (const t of tables(p)) {
      const h = t.header.map((x) => x.toLowerCase());
      const iOp = h.indexOf('operation'), iOwner = h.indexOf('owner'), iResp = h.indexOf('responsibility'), iTest = h.indexOf('test');
      if (iOp < 0) continue;
      if (iOwner < 0 || iResp < 0 || iTest < 0) { fail(rel(p), t.headerLine, 'operation table needs Owner, Responsibility and Test columns'); continue; }
      for (const r of t.rows) {
        n++;
        const ops = r.cells[iOp].replace(/`/g, '').match(/\b(QUERY|COMMAND|EVENT)\s+[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+/g) ?? [];
        if (ops.length !== 1) { fail(rel(p), r.line, `row must define exactly one operation: QUERY, COMMAND or EVENT and a dotted name (found ${ops.length})`); continue; }
        const op = ops[0].replace(/\s+/, ' ');
        const name = op.split(' ')[1];
        if (seenOp.has(name)) fail(rel(p), r.line, `duplicate operation ${name} (also line ${seenOp.get(name)})`); else seenOp.set(name, r.line);
        if (!r.cells[iOwner]) fail(rel(p), r.line, `${op} has no owner`);
        if (!r.cells[iResp] || /;|\band\b.*\band\b/i.test(r.cells[iResp])) fail(rel(p), r.line, `${op} responsibility must be one job`);
        const ids = r.cells[iTest].match(/\bT-API-\d{3}\b/g) ?? [];
        if (ids.length !== 1) fail(rel(p), r.line, `${op} needs exactly one T-API contract test id`);
        for (const id of ids) { if (seenT.has(id)) fail(rel(p), r.line, `duplicate ${id}`); else seenT.set(id, r.line); }
      }
    }
    if (n === 0) fail(rel(p), 0, 'no operation table rows found');
    if (/\b(GET|POST|PUT|PATCH|DELETE)\s+\/v1\//.test(text[p])) fail(rel(p), 0, 'HTTP endpoints are not part of the contract (ADR-0025)');
    stats.operations = n;
  }
}

// ── 8. Config manifest: every field unique and traced to a requirement ────────
{
  const p = specFile('18');
  if (text[p]) {
    const seen = new Map(); let n = 0;
    for (const t of tables(p)) {
      if (!/^field id$/i.test(t.header[0] ?? '')) continue;
      const iReq = t.header.findIndex((h) => /^req$/i.test(h));
      if (iReq < 0) { fail(rel(p), t.headerLine, 'config table needs a Req column'); continue; }
      for (const r of t.rows) {
        n++;
        const id = r.cells[0].replace(/`/g, '');
        if (!/^[a-z][a-z0-9_.{}]+$/.test(id)) fail(rel(p), r.line, `bad field id "${id}"`);
        if (seen.has(id)) fail(rel(p), r.line, `duplicate field ${id}`); else seen.set(id, r.line);
        if (!/REQ-[A-Z]+-\d{3}/.test(r.cells[iReq])) fail(rel(p), r.line, `${id} not traced to a requirement`);
      }
    }
    if (n === 0) fail(rel(p), 0, 'no config field rows found');
    stats.configFields = n;
  }
}

// ── 9. Closed scope (ADR-0023): an excluded broker or instrument is named only as excluded ──
// A line in docs/spec that names one must cite ADR-0023. Decision records are history and exempt.
{
  const EXCLUDED = /\b(Schwab|Tradier|IWM|ES|NQ)\b|\/(ES|NQ)\b/;
  let n = 0;
  for (const p of specFiles) lines(p).forEach((l, i) => {
    if (!EXCLUDED.test(l)) return;
    n++;
    if (!l.includes('ADR-0023')) fail(rel(p), i + 1, `names an excluded broker or instrument without citing ADR-0023: ${l.trim().slice(0, 70)}`);
  });
  stats.excludedScopeMentions = n;
}

// ── 10. Scenario catalogue is complete ──────────────────────────────────────
{
  const p = specFile('26');
  const want = ['NORMAL_SESSION', 'BUY_PARTIAL_FILL_PROTECT', 'TARGET_HIT', 'SHIELD_HARD_STOP_LADDER_TO_MKT',
    'TIME_STOP_PROFIT_LOCK', 'SOFT_STOP_REPRICE', 'MAX_HOLD_EXIT', 'CANCEL_REPLACE_FILL_RACE', 'SPREAD_CREDIT_ENTRY_EXIT',
    'SPREAD_PARTIAL_LEG_REFUSED', 'OSS_SIGNAL_VOG_GO', 'OSS_SIGNAL_VOG_NO_GO', 'VOG_INSUFFICIENT_DATA_REJECT',
    'DRY_RUN_PIPELINE', 'DRY_RUN_MANUAL_BYPASS', 'DRY_RUN_PROTECTS_REAL_EXPOSURE', 'STALE_FEED_BLOCKS_ENTRY',
    'BROKER_DISCONNECT_WITH_OPEN_ORDER', 'INSTRUMENT_SWITCH_PINNED_PROTECTION', 'CONFIG_APPLY_REJECT_ROLLBACK',
    'WEALTH_5_PLAN_TRACKING', 'LATE_FEE_CORRECTION_REVISED', 'ALERT_TELEGRAM_FAIL_RETRY', 'RESTART_RECONCILE'];
  if (text[p]) for (const s of want) if (!text[p].includes(s)) fail(rel(p), 0, `scenario ${s} missing from catalogue`);
  stats.scenarios = want.length;
}

// ── 11. Paths and links: a document never points at a file that is not there ──
{
  const OLD_NAMES = /\b\d{2}b?-(goal-and-requirements|latency|canonical-identities|single-authority-laws|accounting-ledger|database|signals-oss-vog|protection-shields|dry-run-modes|api|gold-register|isolation|decisions|install-update-release|phase-2-slices|product-and-pages|parity-register)\b/;
  const GONE = /docs\/(baseline|handoff|ui-rebuild)\b|\.kiro\/steering\/(?!intellect\.md)[a-z-]+\.md/;
  const living = [...specFiles, ...walk(join(ROOT, 'docs/ui')), join(ROOT, 'docs/README.md'), join(ROOT, 'docs/adr/README.md'),
    join(ROOT, 'README.md'), join(ROOT, 'CLAUDE.md')].filter((p) => existsSync(p));
  let links = 0;
  for (const p of living) {
    const ls = readFileSync(p, 'utf8').split('\n');
    const isRegister = p === join(ROOT, 'docs/adr/README.md');
    ls.forEach((l, i) => {
      for (const m of l.matchAll(/\]\(([^)#\s]+\.md)(#[^)]*)?\)/g)) {
        if (/^[a-z]+:/.test(m[1])) continue;
        links++;
        if (!existsSync(join(dirname(p), m[1]))) fail(rel(p), i + 1, `link to a missing file: ${m[1]}`);
      }
      for (const m of l.matchAll(/`((?:docs|scripts)\/[A-Za-z0-9_./-]+)`/g)) {
        links++;
        if (!existsSync(join(ROOT, m[1]))) fail(rel(p), i + 1, `path does not exist: ${m[1]}`);
      }
      // The signed rows of the decision register are history and keep their old names.
      if (isRegister) return;
      if (OLD_NAMES.test(l)) fail(rel(p), i + 1, `old spec file name: ${l.match(OLD_NAMES)[0]} (cite the number, or the new path)`);
      if (GONE.test(l) && !/pre-rescope/.test(l)) fail(rel(p), i + 1, `points at a removed folder or file: ${l.match(GONE)[0]}`);
    });
  }
  stats.pathsAndLinks = links;
}

// ── 12. Test ids: a mirror id names a requirement that exists (26 §4) ────────
// REQ-RSK-002 is proven by T-RSK-002. Running-number ranges and the two renamed areas are listed in 26 §4.
{
  const MIRROR = new Set(['G', 'A', 'RSK', 'SAF', 'ACC', 'MD', 'SIG', 'PRT', 'SPR', 'WM', 'DRY', 'ALR', 'CFG', 'RSH', 'SEC', 'REL', 'UI', 'PERF', 'TEST']);
  const running = (area, n) => (area === 'A' && n >= 30 && n <= 46) || (area === 'PRT' && n >= 19 && n <= 21);
  const RENAMED = { AREQ: 'A', APIREQ: 'API' };
  let n = 0;
  for (const p of specFiles) lines(p).forEach((l, i) => {
    for (const m of l.matchAll(/\bT-([A-Z]+)-(\d{3})\b/g)) {
      const area = RENAMED[m[1]] ?? m[1];
      if (!RENAMED[m[1]] && (!MIRROR.has(area) || running(area, Number(m[2])))) continue;
      n++;
      const req = `REQ-${area}-${m[2]}`;
      if (!defined.has(req)) fail(rel(p), i + 1, `${m[0]} mirrors ${req}, which is ${retired.has(req) ? 'retired' : 'not defined'}`);
    }
  });
  stats.mirrorTestIds = n;
}

// ── report ─────────────────────────────────────────────────────────────────
console.log('Intellect V2 spec check');
for (const [k, v] of Object.entries(stats)) console.log(`  ${k.padEnd(24)} ${v}`);
if (failures.length) {
  console.log(`\nFAIL — ${failures.length} problem(s):`);
  for (const f of failures) console.log(`  ✗ ${f}`);
  process.exit(1);
}
console.log('\nPASS — all checks green');
