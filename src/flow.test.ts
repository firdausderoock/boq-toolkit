import { expect, test } from 'vitest';
import { advanceFromOutputs, editSource, fileParts, readResult, reachable, type MapRow } from './flow';

const row = (over: Partial<MapRow> = {}): MapRow => ({
  row: 7, no: '1', komponen: 'CPU', status: 'Unverified', boq_items: [], suggested: [2], url: null, text: null, ...over,
});

test('clean-only skips mapping and later steps require a preview', () => {
  expect(advanceFromOutputs(false)).toBe(5);
  expect(advanceFromOutputs(true)).toBe(4);
  expect(reachable(4, 5, false)).toBe(false);
  expect(reachable(6, 5, false)).toBe(false);
  expect(reachable(4, 5, true)).toBe(true);
});

test('no evidence forces Unverified; suggestions and whitespace are not evidence', () => {
  expect(editSource(row({ status: 'Comply', boq_items: [2] }), { boq_items: [], url: '  ' }).status).toBe('Unverified');
  expect(editSource(row(), { status: 'Comply' }).status).toBe('Unverified');
});

test('linking the first source confirms Comply; later edits keep the owner choice', () => {
  const linked = editSource(row(), { boq_items: [2] });
  expect(linked.status).toBe('Comply');
  const unverified = editSource(linked, { status: 'Unverified' });
  expect(editSource(unverified, { text: 'Letter' }).status).toBe('Unverified');
});

test('read result keeps scanned and lock files disabled with mockup labels', () => {
  const base = { name: 'x', reason: '', default_selected: false, summary: null, requirements: null, lock: false };
  expect(readResult({ ...base, kind: 'po', unreadable: true, error: 'scanned PDF (no text layer)' })).toEqual(['scanned PDF · can\'t read', 'bad']);
  expect(readResult({ ...base, kind: 'other', unreadable: true, error: null, lock: true })).toEqual(['ignored', 'mut']);
  const summary = { format: 'xlsx' as const, units: 1, items: 47, high: 46, medium: 1, low: 0, nodes: 2 };
  expect(readResult({ ...base, kind: 'po', unreadable: false, error: null, summary })).toEqual(['reference only · 47 items · 1 Medium', 'warn']);
  expect(readResult({ ...base, kind: 'boq', unreadable: false, error: null, summary: { ...summary, items: 1, high: 1, medium: 0 } })[0]).toBe('1 sheet · 1 item · all High');
});

test('file names split only after _ - . and rejoin losslessly', () => {
  const name = 'BoQ_QSYN server-clean_v1.xlsx';
  expect(fileParts(name)).toEqual(['BoQ_', 'QSYN server-', 'clean_', 'v1.', 'xlsx']);
  expect(fileParts(name).join('')).toBe(name);
  expect(fileParts('plain')).toEqual(['plain']);
});
