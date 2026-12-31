<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { Bridge, FileRow, Kind, Output, Sheet, Work } from './bridge';
  import { STEPS, advanceFromOutputs, editSource, fileParts, hasSource, kinds, reachable, readResult, sourceLabel } from './flow';
  import type { MapRow, Status } from './flow';
  import SourcePicker from './SourcePicker.svelte';
  import Preview from './Preview.svelte';
  import SpecTranslator from './SpecTranslator.svelte';

  let { api }: { api: Bridge } = $props();
  let mode = $state<'boq' | 'spec'>('boq');
  type Selected = FileRow & { id: number; selected: boolean };
  const labels = Object.entries(kinds);
  const later = [
    ['PO split', 'Hardware & Software / Services & Care Pack.'],
    ['BoQ diff', 'Compare 2 BoQ revisions: added, removed and changed qty.'],
    ['Customer quote', 'From the CF, with cost/margin columns blocked.'],
    ['BoQ vs PO / NQ check', 'Flag part numbers or quantities that differ between files.'],
  ];
  let step = $state(1);
  let reached = $state(1);
  let heading: HTMLElement;
  let main: HTMLElement;
  let busy = $state('');
  let error = $state('');
  let warning = $state('');
  let deep = $state(true);
  let folder = $state('');
  let recent = $state<string[]>([]);
  let files = $state<Selected[]>([]);
  let clean = $state(true);
  let toc = $state(true);
  let boq = $state<number | null>(null);
  let template = $state<number | null>(null);
  let nodes = $state('');
  let detectedNodes = $state(false);
  let work = $state<Work | null>(null);
  let sheets = $state<Sheet[]>([]);
  let outputs = $state<Output[]>([]);
  let mapRow = $state<number | null>(null);
  let mapTrigger: HTMLButtonElement | null = null;
  let boqFiles = $derived(files.filter(f => f.selected && f.kind === 'boq' && !f.unreadable));
  let tocFiles = $derived(files.filter(f => f.selected && f.kind === 'toc' && !f.unreadable));
  let selectedSource = $derived(work?.mapping.requirements.find(r => r.row === mapRow));

  onMount(() => {
    let stop: (() => void) | undefined;
    let destroyed = false;
    void api.recent().then(list => { recent = list; }).catch(fail);
    void api.onDrop(() => { if (mode === 'boq' && step === 1) void pick('drop'); }).then(unlisten => {
      if (destroyed) unlisten(); else stop = unlisten;
    }).catch(fail);
    return () => { destroyed = true; stop?.(); };
  });

  function fail(e: unknown) { error = String(e); }
  async function run(label: string, f: () => Promise<void>) {
    if (busy) return;
    busy = label;
    error = '';
    try { await f(); } catch (e) { fail(e); } finally { busy = ''; }
  }
  async function go(n: number) {
    if (n === step) return;
    step = n;
    reached = Math.max(reached, n);
    error = '';
    await tick();
    main.scrollTo(0, 0);
    heading.focus();
  }
  function invalidate(from: number) {
    reached = Math.min(reached, from);
    if (from <= 3) work = null;
    sheets = [];
    outputs = [];
  }
  async function pick(source: 'picker' | 'recent' | 'drop' | 'current', index?: number) {
    await run(source === 'picker' ? 'Choose a folder…' : 'Reading folder…', async () => {
      const found = await api.scan(source, deep, index);
      if (!found) return;
      folder = found.folder;
      files = found.files.map((f, id) => ({ ...f, id, selected: f.default_selected }));
      clean = true;
      toc = files.some(f => f.selected && f.kind === 'toc');
      boq = null;
      template = null;
      nodes = '';
      detectedNodes = false;
      warning = found.warning ?? '';
      invalidate(1);
      // Refresh in the background so the busy notice clears as the table appears.
      void api.recent().then(list => { recent = list; }).catch(fail);
      if (source !== 'current') await go(2);
    });
  }
  function selectBoq(id: number | null) {
    boq = id;
    const current = boqFiles.find(f => f.id === id)?.summary?.nodes;
    nodes = current?.toString() ?? '';
    detectedNodes = !!current;
  }
  async function chooseOutputs() {
    if (!boqFiles.some(f => f.id === boq)) selectBoq(boqFiles[0]?.id ?? null);
    if (!tocFiles.some(f => f.id === template)) template = tocFiles[0]?.id ?? null;
    if (template === null) toc = false;
    await go(3);
  }
  async function forward() {
    if (boq === null || !(clean || toc)) return;
    const count = nodes.trim();
    if (toc && count && (!/^\d+$/.test(count) || Number(count) < 1 || Number(count) > 4294967295)) {
      fail('Enter a positive whole node count.');
      return;
    }
    await run('Reading source BoQ…', async () => {
      if (!work) work = await api.prepare({ boq: boq!, toc: toc ? template : null, clean, nodes: toc && count ? Number(count) : null });
      const next = advanceFromOutputs(toc);
      if (next === 5) sheets = await api.preview($state.snapshot(work.mapping));
      await go(next);
    });
  }
  function editRow(row: MapRow, patch: Parameters<typeof editSource>[1]) {
    if (!work) return;
    const i = work.mapping.requirements.findIndex(r => r.row === row.row);
    work.mapping.requirements[i] = editSource(row, patch);
    invalidate(4);
  }
  async function preview() {
    await run('Preparing preview…', async () => {
      if (!work) return;
      sheets = await api.preview($state.snapshot(work.mapping));
      await go(5);
    });
  }
  async function save() {
    await run('Exporting versioned files…', async () => {
      if (!work) return;
      outputs = await api.export($state.snapshot(work.mapping));
      await go(6);
    });
  }
</script>

<div class="win">
  <nav class="side" aria-label="Tools and steps">
    <div class="brand"><img src="/logo.svg" alt="" width="22" height="22">BoQ Toolkit</div>
    <div class="modes" role="group" aria-label="Tool">
      <button aria-pressed={mode === 'boq'} onclick={() => { mode = 'boq'; }}>BoQ flow</button>
      <button aria-pressed={mode === 'spec'} onclick={() => { mode = 'spec'; }}>Spec Translator</button>
    </div>
    {#if mode === 'boq'}{#each STEPS as title, i}
      <button class="step" aria-current={step === i + 1 ? 'step' : undefined}
        disabled={!!busy || !reachable(i + 1, reached, toc)} onclick={() => go(i + 1)}>
        <b aria-hidden="true">{i + 1}</b>{title}
      </button>
    {/each}{/if}
  </nav>
  <SpecTranslator {api} hidden={mode !== 'spec'} />
  <main class="main" bind:this={main} hidden={mode !== 'boq'}>
    <header>
      <h1 tabindex="-1" bind:this={heading}>{step === 1 ? 'Select a deal folder' : step === 2 ? `Files found · ${files.length}` : step === 4 ? 'Map requirements to BoQ items' : step === 5 ? (toc ? 'Preview: ToC (side-by-side, from your template)' : 'Preview: Clean BoQ') : STEPS[step - 1]}</h1>
      <div role="status" class={busy || warning ? 'notice' : 'sr-only'}>{busy || warning}</div>
      {#if error}<p role="alert" class="notice bad">{error}</p>{/if}
    </header>
    <fieldset disabled={!!busy} class="screen">
      {#if step === 1}
        <p class="sub">Choose one deal folder. The app reads only the files directly inside it (optionally one level of subfolders) and never changes them.</p>
        <div class="drop">Drag a folder here, or <button class="btn" onclick={() => pick('picker')}>Choose folder…</button>
          {#if folder}<br><button class="path" onclick={() => go(2)} title="Return to files found">…/{folder}/</button>{/if}
          <br><label class="deep"><input type="checkbox" bind:checked={deep} onchange={() => { if (folder) void pick('current'); }}> Include subfolders (1 level)</label>
        </div>
        <div class="card spaced"><b>Recent</b><div class="recent">
          {#each recent as name, i}<button class="recent-link" onclick={() => pick('recent', i)}>{name}</button>{:else}<span class="mut">No recent folders</span>{/each}
        </div></div>
      {:else if step === 2}
        <p class="sub">Each file is classified automatically from its content and name. You can change the type. Line items are read only from the files you tick.</p>
        <div class="card table-scroll">
          <table class="f">
            <thead><tr><th scope="col"><span class="sr-only">Use</span></th><th scope="col">File</th><th scope="col">Type</th><th scope="col">Read result</th></tr></thead>
            <tbody>{#each files as f (f.id)}
              <tr><td><input type="checkbox" aria-label={'Use ' + f.name} disabled={f.unreadable} bind:checked={f.selected} onchange={() => invalidate(2)}></td>
                <th scope="row" class="fname">{#each fileParts(f.name) as part}{part}<wbr>{/each}</th><td>
                  {#if f.unreadable}<span class={'tag t-' + f.kind}>{f.lock ? 'Excel lock file' : kinds[f.kind]}</span>
                  {:else}<select aria-label={'Type for ' + f.name} title={f.reason} class={'tag t-' + f.kind} bind:value={f.kind} onchange={() => invalidate(2)}>
                    {#each labels as [k, label]}<option value={k as Kind}>{label}</option>{/each}
                  </select>{/if}
                </td><td class={readResult(f)[1]} title={f.error ?? undefined}>{readResult(f)[0]}</td>
              </tr>
            {:else}<tr><td colspan="4" class="mut">No files found</td></tr>{/each}</tbody>
          </table>
        </div>
        <div class="foot"><button class="btn g" onclick={() => go(1)}>Back</button><button class="btn" onclick={chooseOutputs}>Next</button></div>
      {:else if step === 3}
        <p class="sub">Tick what you need from this folder. Each output is a new versioned file saved next to its source.</p>
        <div class="opts">
          <label class={['opt', clean && 'on']}><input type="checkbox" bind:checked={clean} onchange={() => invalidate(3)}><span><strong>Clean BoQ</strong><span>Product # · Qty · Description. Headers at B5, plain cells, option codes removed.</span></span></label>
          <label class={['opt', toc && 'on']}><input type="checkbox" bind:checked={toc} disabled={!tocFiles.length} onchange={() => invalidate(3)}><span><strong>ToC from template</strong><span>Fills the side-by-side ToC and its BoQ sheet. Needs a ToC template in the folder.</span></span></label>
          {#each later as [title, description]}
            <label class="opt later"><input type="checkbox" disabled><span><strong>{title} <small>later</small></strong><span>{description}</span></span></label>
          {/each}
        </div>
        <div class="card spaced"><b>Settings</b><div class="settings">
          <label for="nodes">Identical servers (nodes)</label><div class="node-wrap"><input id="nodes" type="text" inputmode="numeric" bind:value={nodes} maxlength="10" disabled={!toc} oninput={() => { detectedNodes = false; invalidate(3); }} aria-describedby={detectedNodes ? 'detected' : undefined}>{#if detectedNodes}<small id="detected">(detected from base model qty)</small>{/if}</div>
          <label for="boq">{toc ? 'Source BoQ for ToC' : 'Source BoQ'}</label><select id="boq" bind:value={boq} onchange={() => { selectBoq(boq); invalidate(3); }}>
            {#if !boqFiles.length}<option value={null}>No BoQ / CF selected</option>{/if}
            {#each boqFiles as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
          </select>
          {#if toc && tocFiles.length > 1}
            <label for="template">ToC template</label><select id="template" bind:value={template} onchange={() => invalidate(3)}>{#each tocFiles as f (f.id)}<option value={f.id}>{f.name}</option>{/each}</select>
          {/if}
        </div></div>
        <div class="foot"><button class="btn g" onclick={() => go(2)}>Back</button><button class="btn" disabled={boq === null || !(clean || toc)} onclick={forward}>Next</button></div>
      {:else if step === 4 && work}
        <p class="sub">The app reads each requirement row from the ToC template and suggests BoQ items by keyword (Processor = CPU kit, Memory = DIMM…). You confirm or change them. Status stays <b>Unverified</b> until a source is linked.</p>
        <div class="map-wrap"><table class="mapl">
          <thead><tr><th scope="col">Requirement (from template)</th><th scope="col">Source: BoQ item(s) / URL / text</th><th scope="col">Status</th></tr></thead>
          <tbody>{#each work.mapping.requirements as r (r.row)}
            <tr><th scope="row" title={work.template?.requirements.find(t => t.row === r.row)?.spec}>{r.no} · {r.komponen}</th>
              <td><button class={['source', !hasSource(r) && (r.suggested.length ? 'warn' : 'mut')]} aria-label={'Edit source for ' + r.komponen}
                onclick={(e) => { mapTrigger = e.currentTarget; mapRow = r.row; }}>
                {sourceLabel(r) || (r.suggested.length ? `No. ${r.suggested.slice(0, 4).join(', ')}${r.suggested.length > 4 ? ' …' : ''} (${r.suggested.length} suggested)` : 'no source linked')}
              </button></td>
              <td><select aria-label={'Status for ' + r.komponen} class={r.status === 'Comply' ? 'ok' : 'warn'}
                disabled={!hasSource(r)} value={r.status} onchange={(e) => editRow(r, { status: e.currentTarget.value as Status })}>
                {#if hasSource(r)}<option value="Comply">Comply</option>{/if}
                <option value="Unverified">Unverified</option>
              </select></td></tr>
          {:else}<tr><td colspan="3" class="mut">No requirements found</td></tr>{/each}</tbody>
        </table></div>
        <div class="foot"><button class="btn g" onclick={() => go(3)}>Back</button><button class="btn" onclick={preview}>Preview</button></div>
      {:else if step === 5}
        <Preview {sheets} />
        <div class="foot"><button class="btn g" onclick={() => go(toc ? 4 : 3)}>Back</button><button class="btn" onclick={save}>Export</button></div>
      {:else if step === 6}
        <p class="sub">New files only. Originals are untouched.</p>
        <div class="card table-scroll"><table class="f">
          <thead><tr><th scope="col">Output</th><th scope="col">File</th><th scope="col">Check</th></tr></thead>
          <tbody>{#each outputs as o (o.kind)}
            <tr><th scope="row">{o.kind}</th><td class="fname">{#if o.file}{#each fileParts(o.file) as part}{part}<wbr>{/each}{:else}Not written{/if}</td>
              {#if o.error}<td class="bad">{o.error}</td>
              {:else if o.report}
                <td class={!o.report.structure.pass ? 'bad' : o.report.unverified || o.report.screenshots_needed.length || o.report.per_unit_flags.length ? 'warn' : 'ok'}>
                  {o.report.requirements} requirements · {o.report.unverified} Unverified · {o.report.structure.pass ? 'template structure unchanged' : 'unexpected template changes'}
                  {#if o.report.screenshots_needed.length} · {o.report.screenshots_needed.length} screenshots needed{/if}
                  {#if o.report.per_unit_flags.length} · {o.report.per_unit_flags.length} Qty Per-Unit left empty{/if}
                  {#if !o.report.structure.pass}<details><summary>Structure check details</summary>{o.report.structure.diffs.join('; ')}</details>{/if}
                </td>
              {:else}<td class="ok">{o.rows} rows · matches source</td>{/if}
            </tr>
          {/each}</tbody>
        </table></div>
        <div class="foot"><button class="btn g" onclick={() => go(5)}>Back</button><button class="btn" disabled={!outputs.some(o => !!o.file)} onclick={() => run('Opening Finder…', api.finder)}>Show in Finder</button></div>
      {/if}
    </fieldset>
  </main>
</div>

{#if selectedSource && work}
  <SourcePicker row={selectedSource} items={work.items} spec={work.template?.requirements.find(r => r.row === mapRow)?.spec ?? ''}
    save={(patch) => editRow(selectedSource!, patch)} close={() => { mapRow = null; mapTrigger?.focus(); mapTrigger = null; }} />
{/if}
