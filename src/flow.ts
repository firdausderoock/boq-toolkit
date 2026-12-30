import type { FileRow, Kind } from './bridge';

export const kinds: Record<Kind, string> = {
  boq: 'BoQ / CF', nq: 'HPE NQ', po: 'PO', toc: 'ToC template', tender_spec: 'Tender spec', other: 'Other',
};

// File names wrap only after _ - . (rendered with <wbr>), never mid-word.
export const fileParts = (name: string): string[] => name.split(/(?<=[_.-])/);

export function readResult(f: FileRow): [string, string] {
  if (f.lock) return ['ignored', 'mut'];
  if (f.error) return [f.error.includes('scanned PDF') ? "scanned PDF · can't read" : f.error, 'bad'];
  if (f.kind === 'toc') return f.requirements === null ? ['Check template at Next', 'warn']
    : [`Side-by-side · ${f.requirements} requirements · BoQ sheet`, 'ok'];
  if (f.kind === 'tender_spec') return ['not read in v1', 'mut'];
  const s = f.summary;
  if (!s) return [f.reason, 'mut'];
  const unit = s.format === 'pdf' ? 'page' : s.format === 'docx' ? 'table' : 'sheet';
  const prefix = f.kind === 'po' ? 'reference only' : `${s.units} ${unit}${s.units === 1 ? '' : 's'}`;
  const flags = [s.medium && `${s.medium} Medium`, s.low && `${s.low} Low`].filter(Boolean);
  return [[prefix, `${s.items} item${s.items === 1 ? '' : 's'}`, ...flags, !flags.length && s.items && 'all High'].filter(Boolean).join(' · '),
    s.low ? 'bad' : f.kind === 'po' || s.medium || !s.items ? 'warn' : 'ok'];
}

export type Status = 'Comply' | 'Unverified';

export interface MapRow {
  row: number;
  no: string;
  komponen: string;
  boq_items: number[];
  url: string | null;
  text: string | null;
  status: Status;
  suggested: number[];
}

export const STEPS = ['Select folder', 'Files found', 'Choose outputs', 'Map requirements', 'Preview ToC', 'Export'] as const;

/** Step 3 → 4 when the ToC is wanted, else straight to the preview. */
export const advanceFromOutputs = (toc: boolean) => (toc ? 4 : 5);

/** Sidebar: only steps already reached; mapping only when the ToC output is on. */
export const reachable = (target: number, reached: number, toc: boolean) =>
  target <= reached && (target !== 4 || toc);

export const hasSource = (r: Pick<MapRow, 'boq_items' | 'url' | 'text'>) =>
  r.boq_items.length > 0 || !!r.url?.trim() || !!r.text?.trim();

/** Apply a source edit; without any evidence the row can only be Unverified (backend enforces the same). */
export function editSource(r: MapRow, patch: Partial<Pick<MapRow, 'boq_items' | 'url' | 'text' | 'status'>>): MapRow {
  const next = { ...r, ...patch };
  next.status = !hasSource(next) ? 'Unverified' : patch.status ?? (hasSource(r) ? r.status : 'Comply');
  return next;
}

export function sourceLabel(r: MapRow): string {
  const parts: string[] = [];
  if (r.boq_items.length) parts.push(`No. ${r.boq_items.join(', ')}`);
  if (r.url?.trim()) parts.push('URL');
  if (r.text?.trim()) parts.push(`Text: "${r.text.trim()}"`);
  return parts.join(' + ');
}
