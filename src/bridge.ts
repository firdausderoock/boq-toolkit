import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { MapRow } from './flow';

export type Kind = 'boq' | 'nq' | 'po' | 'toc' | 'tender_spec' | 'other';
export interface Summary { format: 'xlsx' | 'xls' | 'xlsb' | 'ods' | 'csv' | 'docx' | 'pdf'; units: number; items: number; high: number; medium: number; low: number; nodes: number | null }
export interface FileRow {
  name: string; kind: Kind; reason: string; unreadable: boolean; error: string | null;
  default_selected: boolean; summary: Summary | null; requirements: number | null; lock: boolean;
}
export interface Scanned { folder: string; files: FileRow[]; warning: string | null }
export interface Item { part_no: string; qty: number; description: string }
export interface Mapping { nodes: number | null; requirements: MapRow[] }
export interface Work { items: Item[]; mapping: Mapping; clean: boolean; template: { requirements: { row: number; spec: string }[] } | null }
export interface Cell { v: string; cls: string; colspan: number; rowspan: number; shot: string | null }
export interface Sheet { tab: string; cols: string[]; rows: { n: number; cells: Cell[] }[]; truncated: boolean }
export interface Report {
  requirements: number; comply: number; unverified: number; images: number; boq_rows: number;
  screenshots_needed: unknown[]; per_unit_flags: unknown[]; structure: { pass: boolean; diffs: string[] };
}
export interface Output { kind: string; file: string | null; rows: number; report: Report | null; error: string | null }
export interface Options { boq: number; clean: boolean; toc: number | null; nodes: number | null }

export type Unit = 'gb' | 'tb' | 'ghz' | 'core' | 'w' | 'gbps' | 'u' | 'port' | 'year' | 'count' | 'level';
export interface Constraint {
  component: string; attr: string; op: 'ge' | 'le' | 'eq' | 'range'; value: number; value_hi: number | null;
  unit: Unit; equivalent_ok: boolean; note: string | null; raw: string;
}
export interface Citation { file: string; page: number; raw_line: string }
export interface Candidate { sku: string; description: string; platform: string; value: number; citation: Citation }
export type Verdict =
  | { verdict: 'meets'; best: Candidate; more: Candidate[] }
  | { verdict: 'cannot_meet'; near_miss: Candidate }
  | { verdict: 'unverified'; reason: string };
export interface MatchResult { line: string; constraint: Constraint | null; platform: string | null; equivalent_ok: boolean; verdict: Verdict }
export interface Matches { results: MatchResult[]; searched_files: string[] }
export interface IndexStatus {
  folder: string; files: number; pages: number; rows: number; unreadable_pages: string[]; ms: number;
  reindexed: number; platforms: string[]; file_errors: string[]; warning: string | null;
}

// The UI receives labels and session indexes only; Rust keeps every filesystem path.
export const bridge = {
  recent: () => invoke<string[]>('recent'),
  scan: (source: 'picker' | 'recent' | 'drop' | 'current', deep: boolean, index?: number) =>
    invoke<Scanned | null>('scan_folder', { source, deep, index }),
  prepare: (options: Options) => invoke<Work>('prepare', { options }),
  preview: (mapping: Mapping) => invoke<Sheet[]>('preview_sheets', { mapping }),
  export: (mapping: Mapping) => invoke<Output[]>('export_files', { mapping }),
  finder: () => invoke<void>('show_in_finder'),
  onDrop: (f: () => void) => listen('deal-dropped', f),
  specRecent: () => invoke<string[]>('spec_recent'),
  specIndex: (source: 'picker' | 'recent' | 'current', index?: number) =>
    invoke<IndexStatus | null>('spec_index', { source, index }),
  specQuery: (text: string, platforms: string[]) => invoke<Matches>('spec_query', { text, platforms }),
  specLoad: () => invoke<{ name: string; text: string } | null>('spec_load_file'),
  specCopyTsv: () => invoke<number>('spec_copy_tsv'),
  specSaveXlsx: () => invoke<string | null>('spec_save_xlsx'),
  copyText: (text: string) => invoke<void>('copy_text', { text }),
  onSpecProgress: (f: (p: { done: number; total: number }) => void) =>
    listen<{ done: number; total: number }>('spec-progress', e => f(e.payload)),
};
export type Bridge = typeof bridge;
