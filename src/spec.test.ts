import { expect, test } from 'vitest';
import type { Candidate, Constraint, IndexStatus, MatchResult, Matches, Verdict } from './bridge';
import { VERDICTS, compare, constraintText, displayRows, indexSummary, sourceCopy } from './spec';

const cand = (sku: string, platform = 'DL380 Gen11'): Candidate => ({
  sku, description: `desc ${sku}`, platform, value: 16, citation: { file: 'dl380.pdf', page: 12, raw_line: `${sku} Intel Xeon 16-core` },
});
const cons = (over: Partial<Constraint> = {}): Constraint => ({
  component: 'cpu', attr: 'cores', op: 'ge', value: 16, value_hi: null, unit: 'core', equivalent_ok: false, note: null, raw: '', ...over,
});
const res = (line: string, platform: string | null, verdict: Verdict, c: Constraint | null = cons()): MatchResult =>
  ({ line, constraint: c, platform, equivalent_ok: false, verdict });

test('every verdict has a label and colour; Cannot meet is red, Unverified amber', () => {
  expect(VERDICTS.meets).toEqual(['Meets', 'ok']);
  expect(VERDICTS.cannot_meet).toEqual(['Cannot meet', 'bad']);
  expect(VERDICTS.unverified).toEqual(['Unverified', 'warn']);
});

test('constraint text: operators, range, decimal trim, units, unparsed', () => {
  expect(constraintText(cons())).toBe('cpu cores ≥\u00a016\u00a0cores');
  expect(constraintText(cons({ component: 'cpu', attr: 'clock', op: 'le', value: 2.4000001, unit: 'ghz' }))).toBe('cpu clock ≤\u00a02.4\u00a0GHz');
  expect(constraintText(cons({ component: 'memory', attr: 'max_capacity', op: 'range', value: 2, value_hi: 4, unit: 'tb' })))
    .toBe('memory max capacity 2–4\u00a0TB');
  expect(constraintText(cons({ component: 'raid', attr: 'level', op: 'eq', value: 5, unit: 'level' }))).toBe('raid level =\u00a05');
  expect(constraintText(null)).toBe('');
});

test('display rows: one per candidate, spans group them, unverified keeps one empty row', () => {
  const m: Matches = { searched_files: [], results: [
    res('CPU 16 core', 'DL380 Gen11', { verdict: 'meets', best: cand('P1-B21'), more: [cand('P2-B21')] }),
    res('CPU 16 core', 'DL385 Gen11', { verdict: 'cannot_meet', near_miss: cand('P3-B21', 'DL385 Gen11') }),
    res('Garansi', null, { verdict: 'unverified', reason: 'not parsed' }, null),
  ] };
  const rows = displayRows(m);
  expect(rows.map(r => [r.cand?.sku ?? null, r.span, r.first, r.lineSpan])).toEqual([
    ['P1-B21', 2, true, 3], ['P2-B21', 2, false, 0], ['P3-B21', 1, true, 0], [null, 1, true, 1],
  ]);
  expect(sourceCopy(rows[0].cand!)).toBe('dl380.pdf p.12: P1-B21 Intel Xeon 16-core');
});

test('compare: worst verdict per cell, null platform applies to all, missing platform is unverified', () => {
  const ok = (sku: string): Verdict => ({ verdict: 'meets', best: cand(sku), more: [] });
  const m: Matches = { searched_files: [], results: [
    res('CPU', 'A', ok('P1-B21')), res('CPU', 'A', ok('P2-B21'), cons({ attr: 'clock' })), res('CPU', 'B', ok('P3-B21')),
    res('CPU', 'B', { verdict: 'cannot_meet', near_miss: cand('P4-B21') }, cons({ attr: 'clock' })),
    res('PSU 800 W', 'A', ok('P5-B21')),
    res('Rak 2U', null, { verdict: 'unverified', reason: 'no rack rows in the searched files' }),
  ] };
  const c = compare(m, ['A', 'B']);
  expect(c.rows.map(r => r.cells.map(x => x.kind))).toEqual([
    ['meets', 'cannot_meet'], ['meets', 'unverified'], ['unverified', 'unverified'],
  ]);
  expect(c.rows[0].cells[0].skus).toEqual(['P1-B21', 'P2-B21']);
  expect(c.rows[0].cells[1]).toMatchObject({ skus: [], nearest: 'P4-B21' });
  expect(c.rows[0].cells[1].reasons).toEqual(['cpu clock ≥\u00a016\u00a0cores: nearest P4-B21']);
  expect(c.rows[1].cells[1]).toMatchObject({ kind: 'unverified', skus: [], nearest: null, reasons: ['no rows on B'] });
  expect(c.fits).toEqual([2, 0]);
});

test('index summary counts with plurals', () => {
  const s: IndexStatus = { folder: 'qs', files: 12, pages: 1480, rows: 3021, unreadable_pages: ['a.pdf p.3'], ms: 8420,
    reindexed: 0, platforms: Array(9).fill('x'), file_errors: [], warning: null };
  expect(indexSummary(s)).toBe('12 files · 9 platforms · 1,480 pages · 3,021 rows · 1 unreadable page · 8.4 s');
});
