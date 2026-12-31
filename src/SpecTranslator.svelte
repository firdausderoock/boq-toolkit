<script lang="ts">
  import { onMount } from 'svelte';
  import type { Bridge, IndexStatus, Matches } from './bridge';
  import { VERDICTS, compare, constraintText, displayRows, indexSummary, sourceCopy, sourceLabel } from './spec';

  let { api, hidden = false }: { api: Bridge; hidden?: boolean } = $props();
  let busy = $state('');
  let info = $state('');
  let error = $state('');
  let recent = $state<string[]>([]);
  let status = $state<IndexStatus | null>(null);
  let text = $state('');
  let loaded = $state('');
  let picked = $state<string[]>([]);
  let matches = $state<Matches | null>(null);
  let queried = $state<string[]>([]);
  let view = $state<'lines' | 'compare'>('lines');
  let rows = $derived(matches ? displayRows(matches) : []);
  let grid = $derived(matches ? compare(matches, queried) : null);

  onMount(() => {
    let stop: (() => void) | undefined;
    let destroyed = false;
    void api.specRecent().then(list => { recent = list; }).catch(fail);
    void api.onSpecProgress(p => { if (busy) busy = `Indexing library… ${p.done} of ${p.total} files`; }).then(unlisten => {
      if (destroyed) unlisten(); else stop = unlisten;
    }).catch(fail);
    return () => { destroyed = true; stop?.(); };
  });

  function fail(e: unknown) { error = String(e); }
  async function run(label: string, f: () => Promise<void>) {
    if (busy) return;
    busy = label;
    error = '';
    info = '';
    try { await f(); } catch (e) { fail(e); } finally { busy = ''; }
  }
  async function index(source: 'picker' | 'recent' | 'current', i?: number) {
    await run(source === 'picker' ? 'Choose a QuickSpecs folder…' : 'Indexing library…', async () => {
      const s = await api.specIndex(source, i);
      if (!s) return;
      status = s;
      picked = [...s.platforms];
      matches = null;
      info = s.warning ?? `Indexed: ${indexSummary(s)}`;
      void api.specRecent().then(list => { recent = list; }).catch(fail);
    });
  }
  async function query() {
    if (!status || !text.trim() || !picked.length) return;
    await run('Matching spec lines…', async () => {
      const all = picked.length === status!.platforms.length;
      const platforms = status!.platforms.filter(p => picked.includes(p));
      matches = await api.specQuery(text, all ? [] : platforms);
      queried = platforms;
      const lines = new Set(matches.results.map(r => r.line)).size;
      info = `${lines} spec line${lines === 1 ? '' : 's'} matched against ${matches.searched_files.length} files.`;
    });
  }
  async function load() {
    await run('Choose a spec file…', async () => {
      const f = await api.specLoad();
      if (!f) return;
      text = f.text;
      loaded = f.name;
      info = `Loaded ${f.text.split('\n').length} lines from ${f.name}. Review them, then Find candidates.`;
    });
  }
  const copySource = (s: string) => run('Copying…', async () => { await api.copyText(s); info = 'Source line copied.'; });
  const copyTsv = () => run('Copying…', async () => { info = `Copied ${await api.specCopyTsv()} rows as TSV. Paste into Excel.`; });
  const saveXlsx = () => run('Saving workbook…', async () => {
    const name = await api.specSaveXlsx();
    if (name) info = `Saved ${name}.`;
  });
</script>

<main class="main" {hidden}>
  <header>
    <h1>Spec Translator</h1>
    <div role="status" class={busy || info ? 'notice' : 'sr-only'}>{busy || info}</div>
    {#if error}<p role="alert" class="notice bad">{error}</p>{/if}
  </header>
  <fieldset disabled={!!busy} class="screen">
    <p class="sub">Paste Bahasa tender spec lines. Each line gets candidate options from your own QuickSpecs PDFs, with the file, page and source line. Nothing leaves this Mac.</p>
    <section class="card" aria-labelledby="lib-title">
      <b id="lib-title">QuickSpecs library</b>
      <p class="lib">{#if status}<span class="path">…/{status.folder}/</span> <span>{indexSummary(status)}</span>
        {:else}<span class="mut">No library indexed yet. Choose the folder that holds your QuickSpecs PDFs.</span>{/if}</p>
      {#if status?.unreadable_pages.length || status?.file_errors.length}
        <details class="mut"><summary>Unreadable pages and files (no OCR)</summary>{[...status.file_errors, ...status.unreadable_pages].join(' · ')}</details>
      {/if}
      <div class="row-btns"><button class="btn" onclick={() => index('picker')}>Choose folder…</button>
        <button class="btn g" disabled={!status} onclick={() => index('current')}>Re-index</button></div>
      {#if recent.length}<div class="recent"><span class="mut">Recent:</span>
        {#each recent as name, i}<button class="recent-link" onclick={() => index('recent', i)}>{name}</button>{/each}</div>{/if}
    </section>
    <section class="card">
      <label for="spec-text"><b>Spec lines</b> <span class="mut">one requirement per line{loaded ? ` · from ${loaded}` : ''}</span></label>
      <textarea id="spec-text" class="spec-input" rows="7" bind:value={text} aria-describedby="spec-keys"
        onkeydown={(e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); void query(); } }}
        placeholder="Prosesor min. 2 x Intel Xeon 2,4 GHz, minimal 16 core per prosesor"></textarea>
      <div class="row-btns"><button class="btn g" onclick={load}>Load from file…</button>
        <small id="spec-keys">⌘↩ to find</small>
        <button class="btn" disabled={!status || !text.trim() || !picked.length} onclick={query}>Find candidates</button></div>
    </section>
    {#if status && status.platforms.length > 1}
      <fieldset class="card plats"><legend><b>Platforms</b> <span class="mut">{picked.length} of {status.platforms.length}</span></legend>
        <button class="recent-link" onclick={() => { picked = picked.length === status!.platforms.length ? [] : [...status!.platforms]; }}>
          {picked.length === status.platforms.length ? 'Clear all' : 'Select all'}</button>
        {#each status.platforms as p}<label><input type="checkbox" value={p} bind:group={picked}> {p}</label>{/each}
      </fieldset>
    {/if}
    {#if matches}
      <div class="tabsx view" role="group" aria-label="Results view">
        <button aria-pressed={view === 'lines'} onclick={() => { view = 'lines'; }}>Spec lines</button>
        <button aria-pressed={view === 'compare'} onclick={() => { view = 'compare'; }}>Compare platforms</button>
      </div>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard scrolling in WebKit) -->
      <div class="card results" role="region" tabindex="0" aria-label="Results">
        {#if view === 'lines'}
          <table class="f st">
            <thead><tr><th scope="col">Spec line</th><th scope="col">Parsed constraint</th><th scope="col">Platform</th>
              <th scope="col">Candidates (SKU, description)</th><th scope="col">Verdict</th><th scope="col">Source</th></tr></thead>
            <tbody>{#each rows as d}
              <tr>
                {#if d.lineSpan}<th scope="rowgroup" rowspan={d.lineSpan}>{d.r.line}</th>{/if}
                {#if d.first}
                  <td rowspan={d.span}>{constraintText(d.r.constraint) || '—'}</td>
                  <td rowspan={d.span} class="nowrap">{d.r.platform ?? '—'}</td>
                {/if}
                {#if d.cand}<td>{#if d.r.verdict.verdict === 'cannot_meet'}<span class="mut">Nearest:</span>{' '}{/if}<b class="sku">{d.cand.sku}</b> {d.cand.description}</td>
                {:else if d.r.verdict.verdict === 'unverified'}<td class="mut">{d.r.verdict.reason}</td>{/if}
                {#if d.first}
                  <td rowspan={d.span}><span class={'pill ' + VERDICTS[d.r.verdict.verdict][1]}>{VERDICTS[d.r.verdict.verdict][0]}</span>
                    {#if d.r.equivalent_ok}<span class="pill setara" title="The line accepts an equivalent (setara)">setara</span>{/if}</td>
                {/if}
                <td>{#if d.cand}<button class="source src" title="Click to copy" aria-label={'Copy source ' + sourceLabel(d.cand)}
                  onclick={() => d.cand && copySource(sourceCopy(d.cand))}><b>{sourceLabel(d.cand)}</b><br>{d.cand.citation.raw_line}</button>{:else}<span class="mut">—</span>{/if}</td>
              </tr>
            {:else}<tr><td colspan="6" class="mut">No spec lines</td></tr>{/each}</tbody>
          </table>
        {:else if grid}
          <table class="f st">
            <thead><tr><th scope="col">Spec line</th>{#each grid.platforms as p, i}<th scope="col">{p}<br><small>{grid.fits[i]} of {grid.rows.length} meet</small></th>{/each}</tr></thead>
            <tbody>{#each grid.rows as row}
              <tr><th scope="row">{row.line}</th>{#each row.cells as c}
                <td title={c.reasons.join('; ') || undefined}><span class={'pill ' + VERDICTS[c.kind][1]}>{VERDICTS[c.kind][0]}</span>
                  {#if c.skus.length}<br><span class="sku">{c.skus.join(', ')}</span>{/if}
                  {#if c.nearest}<br><span class="mut">nearest <span class="sku">{c.nearest}</span></span>{/if}</td>{/each}</tr>
            {/each}</tbody>
          </table>
        {/if}
      </div>
      <p class="mut searched">Searched: {matches.searched_files.length} file{matches.searched_files.length === 1 ? '' : 's'} ({matches.searched_files.join(', ')}). <b>Cannot meet = not in this library.</b></p>
      <div class="foot"><button class="btn g" onclick={copyTsv}>Copy TSV</button><button class="btn" onclick={saveXlsx}>Save XLSX…</button></div>
    {/if}
  </fieldset>
</main>
