#!/usr/bin/env node
// Intellect V2 — specification checker.
//
// The spec is the contract that Phase 2 is built against, so it is tested like code.
// This script has no dependencies. Run from the repo root:  node scripts/check-spec.mjs
// Exit code 0 = all checks pass, 1 = at least one failure (each failure is printed).

import { readFileSync, readdirSync, existsSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(fileURLToPath(new URL('.', import.meta.url)), '..');
const SPEC = join(ROOT, 'docs/spec');
const failures = [];
const stats = {};

const fail = (file, line, msg) => failures.push(`${file}${line ? `:${line}` : ''}  ${msg}`);
const rel = (p) => relative(ROOT, p);

function walk(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    return statSync(p).isDirectory() ? walk(p) : p.endsWith('.md') ? [p] : [];
  });
}

// ── 1. Required files exist ────────────────────────────────────────────────
const REQUIRED_SPEC = [
  '00-index', '01-goal-and-requirements', '02-tech-stack', '03-latency', '04-architecture',
  '05-canonical-identities', '06-single-authority-laws', '07-trade-lifecycle', '08-state-machines',
  '09-accounting-ledger', '10-database', '11-market-data', '12-signals-oss-vog',
  '13-protection-shields', '14-spreads', '15-wealth', '16-dry-run-modes', '17-alerts',
  '17b-v1-lessons', '18-config-manifest', '19-api', '20-invariants', '21-security',
  '22-gold-register', '23-isolation', '24-decisions', '25-install-update-release', '26-testing',
  '27-phase-2-slices', '28-product-and-pages',
];
const REQUIRED_ADR = [
  '0001-rust-engine', '0002-account-authority-actor', '0003-fixed-point-money',
  '0004-journal-group-commit', '0005-ts-rs-contract', '0006-venue-classes',
  '0007-tauri-shell-os-service', '0008-mock-engine-worker', '0009-single-owner-content-packs',
  '0010-licensing-interface', '0011-durable-before-effect', '0012-no-executable-sell-overlap',
  '0013-v1-ui-on-v2-engine', '0014-baseline-eight-crates',
];
const REQUIRED_UI = [
  'dna', 'wireframes/shell', 'wireframes/login', 'wireframes/dashboard', 'wireframes/manual',
  'wireframes/positions', 'wireframes/spreads', 'wireframes/portfolio', 'wireframes/tracking',
  'wireframes/trade-logs', 'wireframes/config',
];
for (const f of REQUIRED_SPEC) if (!existsSync(join(SPEC, `${f}.md`))) fail(`docs/spec/${f}.md`, 0, 'missing required spec file');
for (const f of REQUIRED_ADR) if (!existsSync(join(ROOT, 'docs/adr', `${f}.md`))) fail(`docs/adr/${f}.md`, 0, 'missing required ADR');
for (const f of REQUIRED_UI) if (!existsSync(join(ROOT, 'docs/ui', `${f}.md`))) fail(`docs/ui/${f}.md`, 0, 'missing required UI doc');

const files = [...walk(SPEC), ...walk(join(ROOT, 'docs/adr')), ...walk(join(ROOT, 'docs/ui'))];
const text = Object.fromEntries(files.map((p) => [p, readFileSync(p, 'utf8')]));
const lines = (p) => text[p].split('\n');
const specFile = (name) => join(SPEC, `${name}.md`);

// ── 2. Requirement IDs: defined once in 01, every reference resolves ─────────
const REQ_DEF = /^- \*\*(REQ-[A-Z]+-\d{3})\*\*/;
const REQ_REF = /REQ-[A-Z]+-\d{3}/g;
const defined = new Map();
const reqFile = specFile('01-goal-and-requirements');
if (text[reqFile]) {
  lines(reqFile).forEach((l, i) => {
    const m = l.match(REQ_DEF);
    if (!m) return;
    if (defined.has(m[1])) fail(rel(reqFile), i + 1, `duplicate requirement ${m[1]} (first at line ${defined.get(m[1])})`);
    else defined.set(m[1], i + 1);
    if (!/\bSHALL\b/.test(l)) fail(rel(reqFile), i + 1, `${m[1]} is not written as a SHALL statement`);
  });
}
stats.requirements = defined.size;
let refCount = 0;
for (const p of files) {
  lines(p).forEach((l, i) => {
    for (const id of l.match(REQ_REF) ?? []) {
      refCount++;
      if (!defined.has(id)) fail(rel(p), i + 1, `references undefined requirement ${id}`);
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

// ── 4. Gold register and V1 lessons: each row maps to REQ + test ────────────
for (const [name, prefix] of [['22-gold-register', 'G'], ['17b-v1-lessons', 'L']]) {
  const p = specFile(name);
  if (!text[p]) continue;
  let n = 0;
  for (const t of tables(p)) for (const r of t.rows) {
    if (!new RegExp(`^${prefix}-\\d{2}$`).test(r.cells[0])) continue;
    n++;
    if (!REQ_REF.test(r.raw)) fail(rel(p), r.line, `${r.cells[0]} has no requirement ID`);
    REQ_REF.lastIndex = 0;
    if (!r.raw.match(TEST_ID)) fail(rel(p), r.line, `${r.cells[0]} has no test ID`);
  }
  if (n === 0) fail(rel(p), 0, `no ${prefix}-NN rows found`);
  stats[name] = n;
}

// ── 5. Latency honesty: every signal→fill claim names its venue class ────────
const SIGNAL_FILL = /signal\s*(→|->|-to-|\bto\b)\s*fill/i;
const VENUE_CLASS = /class\s*[ABC]\b|venue class/i;
for (const p of files) lines(p).forEach((l, i) => {
  if (SIGNAL_FILL.test(l) && !VENUE_CLASS.test(l)) fail(rel(p), i + 1, 'signal→fill claim without a venue class (A/B/C)');
});

// ── 6. State machines: every FSM section has a transition table, every row a test ID
{
  const p = specFile('08-state-machines');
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

// ── 7. API: one endpoint per row, one owner, one responsibility, one contract test
{
  const p = specFile('19-api');
  if (text[p]) {
    const seenEp = new Map(); const seenT = new Map();
    let n = 0;
    for (const t of tables(p)) {
      const h = t.header.map((x) => x.toLowerCase());
      const iEp = h.indexOf('endpoint'), iOwner = h.indexOf('owner'), iResp = h.indexOf('responsibility'), iTest = h.indexOf('test');
      if (iEp < 0) continue;
      if (iOwner < 0 || iResp < 0 || iTest < 0) { fail(rel(p), t.headerLine, 'endpoint table needs Owner, Responsibility and Test columns'); continue; }
      for (const r of t.rows) {
        n++;
        const eps = r.cells[iEp].match(/\b(GET|POST|PUT|PATCH|DELETE|WS)\s+\/v1\/\S+/g) ?? [];
        if (eps.length !== 1) { fail(rel(p), r.line, `row must define exactly one endpoint (found ${eps.length})`); continue; }
        const ep = eps[0].replace(/`/g, '');
        if (seenEp.has(ep)) fail(rel(p), r.line, `duplicate endpoint ${ep} (also line ${seenEp.get(ep)})`); else seenEp.set(ep, r.line);
        if (!r.cells[iOwner]) fail(rel(p), r.line, `${ep} has no owner`);
        if (!r.cells[iResp] || /;|\band\b.*\band\b/i.test(r.cells[iResp])) fail(rel(p), r.line, `${ep} responsibility must be one job`);
        const ids = r.cells[iTest].match(/\bT-API-\d{3}\b/g) ?? [];
        if (ids.length !== 1) fail(rel(p), r.line, `${ep} needs exactly one T-API contract test id`);
        for (const id of ids) { if (seenT.has(id)) fail(rel(p), r.line, `duplicate ${id}`); else seenT.set(id, r.line); }
      }
    }
    if (n === 0) fail(rel(p), 0, 'no endpoint table rows found');
    stats.endpoints = n;
  }
}

// ── 8. Config manifest: every field unique and traced to a requirement ────────
{
  const p = specFile('18-config-manifest');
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

// ── 9. UI wireframes: every control traced to a UI requirement ──────────────
{
  let n = 0;
  for (const p of walk(join(ROOT, 'docs/ui/wireframes'))) {
    for (const t of tables(p)) {
      if (!/^control$/i.test(t.header[0] ?? '')) continue;
      for (const r of t.rows) { n++; if (!/REQ-UI-\d{3}/.test(r.raw)) fail(rel(p), r.line, `control "${r.cells[0]}" has no REQ-UI id`); }
    }
  }
  stats.uiControls = n;
}

// ── 10. Scenario catalogue: SPX-first and complete ──────────────────────────
{
  const p = specFile('26-testing');
  const want = ['NORMAL_SESSION', 'BUY_PARTIAL_FILL_PROTECT', 'TARGET_HIT', 'SHIELD_HARD_STOP_LADDER_TO_MKT',
    'TIME_STOP_PROFIT_LOCK', 'SOFT_STOP_REPRICE', 'MAX_HOLD_EXIT', 'CANCEL_REPLACE_FILL_RACE', 'SPREAD_CREDIT_ENTRY_EXIT',
    'SPREAD_PARTIAL_LEG_REFUSED', 'OSS_SIGNAL_VOG_GO', 'OSS_SIGNAL_VOG_NO_GO', 'VOG_INSUFFICIENT_DATA_REJECT',
    'DRY_RUN_PIPELINE', 'DRY_RUN_MANUAL_BYPASS', 'DRY_RUN_PROTECTS_REAL_EXPOSURE', 'STALE_FEED_BLOCKS_ENTRY',
    'BROKER_DISCONNECT_WITH_OPEN_ORDER', 'INSTRUMENT_SWITCH_PINNED_PROTECTION', 'CONFIG_APPLY_REJECT_ROLLBACK',
    'WEALTH_5_PLAN_PROGRESSION', 'LATE_FEE_CORRECTION_REVISED', 'ALERT_TELEGRAM_FAIL_RETRY', 'RESTART_RECONCILE'];
  if (text[p]) for (const s of want) if (!text[p].includes(s)) fail(rel(p), 0, `scenario ${s} missing from catalogue`);
  stats.scenarios = want.length;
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
