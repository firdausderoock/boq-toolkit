import type { Candidate, Constraint, IndexStatus, MatchResult, Matches, Unit, Verdict } from './bridge';

export type Kind = Verdict['verdict'];
// Label + colour class (style.css .ok/.bad/.warn) for each verdict pill.
export const VERDICTS: Record<Kind, [string, string]> = {
  meets: ['Meets', 'ok'], cannot_meet: ['Cannot meet', 'bad'], unverified: ['Unverified', 'warn'],
};
// Worst first: a line fits a platform only when every constraint meets.
const RANK: Record<Kind, number> = { cannot_meet: 0, unverified: 1, meets: 2 };

const OPS = { ge: '≥', le: '≤', eq: '=' } as const;
const UNITS: Record<Unit, string> = {
  gb: 'GB', tb: 'TB', ghz: 'GHz', core: 'cores', w: 'W', gbps: 'Gb/s', u: 'U', port: 'ports', year: 'years', count: '', level: '',
};
const num = (v: number) => String(+v.toFixed(3));

/** `memory capacity ≥ 512 GB`; empty when the line was not parsed. */
export function constraintText(c: Constraint | null): string {
  if (!c) return '';
  const rel = c.op === 'range' ? `${num(c.value)}–${num(c.value_hi ?? c.value)}` : `${OPS[c.op]}\u00a0${num(c.value)}`;
  // no-break spaces keep operator, value and unit together
  return `${c.component} ${c.attr.replaceAll('_', ' ')} ${rel}${UNITS[c.unit] ? '\u00a0' + UNITS[c.unit] : ''}`;
}

export function candidates(v: Verdict): Candidate[] {
  return v.verdict === 'meets' ? [v.best, ...v.more] : v.verdict === 'cannot_meet' ? [v.near_miss] : [];
}

export const sourceLabel = (c: Candidate) => `${c.citation.file} p.${c.citation.page}`;
export const sourceCopy = (c: Candidate) => `${sourceLabel(c)}: ${c.citation.raw_line}`;

export interface DisplayRow { r: MatchResult; cand: Candidate | null; span: number; first: boolean; lineSpan: number }

/** One table row per candidate (none: one row). Result cells span its candidates; the spec line cell spans the
 *  rows of all its results (`lineSpan` is set on the line's first row, 0 elsewhere). */
export function displayRows(m: Matches): DisplayRow[] {
  const rows = m.results.flatMap(r => {
    const cs = candidates(r.verdict);
    return (cs.length ? cs : [null]).map((cand, j) => ({ r, cand, span: Math.max(cs.length, 1), first: j === 0, lineSpan: 0 }));
  });
  let head: DisplayRow | undefined;
  for (const row of rows) {
    if (head?.r.line !== row.r.line) head = row;
    head.lineSpan++;
  }
  return rows;
}

export interface Cell { kind: Kind; skus: string[]; nearest: string | null; reasons: string[] }
export interface Compare { platforms: string[]; rows: { line: string; cells: Cell[] }[]; fits: number[] }

/** Spec lines × the searched platforms. A result with no platform (unparsed, or no rows of that component in any
 *  platform) applies to every column; a platform missing from a parsed line has no rows of that component. */
export function compare(m: Matches, platforms: string[]): Compare {
  const lines = [...new Set(m.results.map(r => r.line))];
  const rows = lines.map(line => ({
    line,
    cells: platforms.map(p => {
      const cell: Cell = { kind: 'meets', skus: [], nearest: null, reasons: [] };
      const rs = m.results.filter(r => r.line === line && (r.platform === p || r.platform === null));
      if (!rs.length) return { kind: 'unverified' as Kind, skus: [], nearest: null, reasons: [`no rows on ${p}`] };
      for (const r of rs) {
        const v = r.verdict;
        if (RANK[v.verdict] < RANK[cell.kind]) cell.kind = v.verdict;
        if (v.verdict === 'meets') cell.skus.push(v.best.sku);
        if (v.verdict === 'unverified') cell.reasons.push(v.reason);
        if (v.verdict === 'cannot_meet') {
          cell.nearest ??= v.near_miss.sku;
          cell.reasons.push(`${constraintText(r.constraint)}: nearest ${v.near_miss.sku}`);
        }
      }
      // Meets SKUs under a worse verdict would read as a fit
      cell.skus = cell.kind === 'meets' ? [...new Set(cell.skus)] : [];
      if (cell.kind !== 'cannot_meet') cell.nearest = null;
      return cell;
    }),
  }));
  const fits = platforms.map((_, i) => rows.filter(r => r.cells[i].kind === 'meets').length);
  return { platforms, rows, fits };
}

const plural = (n: number, w: string) => `${n.toLocaleString('en-US')} ${w}${n === 1 ? '' : 's'}`;

export function indexSummary(s: IndexStatus): string {
  return [plural(s.files, 'file'), plural(s.platforms.length, 'platform'), plural(s.pages, 'page'), plural(s.rows, 'row'),
    plural(s.unreadable_pages.length, 'unreadable page'), `${(s.ms / 1000).toFixed(1)} s`].join(' · ');
}
