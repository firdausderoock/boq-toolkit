<script lang="ts">
  import type { Sheet } from './bridge';
  let { sheets }: { sheets: Sheet[] } = $props();
  let active = $state(0);
  const sheet = $derived(sheets[active] ?? sheets[0]);
</script>

<p class="sub">Read-only preview. Click the sheet tabs. Workbook formatting and image placement can differ in Excel.</p>
<div class="legend">
  <span><i class="sw untouched"></i>Template: never touched</span>
  <span><i class="sw filled"></i>Filled from BoQ</span>
  <span><i class="sw confirmed"></i>Status you confirmed</span>
  <span><i class="sw slot"></i>Screenshot slot</span>
</div>
{#if sheet}
  <div class="xlwrap">
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard scrolling in WebKit) -->
    <div class="xl-scroll" role="region" tabindex="0" aria-label={sheet.tab + ' preview grid'}>
      <table class="x" aria-label={sheet.tab + ' sheet'}>
        <thead><tr><th class="c" scope="col"><span class="sr-only">Row</span></th>{#each sheet.cols as col}<th class="c" scope="col">{col}</th>{/each}</tr></thead>
        <tbody>{#each sheet.rows as row (row.n)}
          <tr><th class="r" scope="row">{row.n}</th>{#each row.cells as cell}
            <td class={cell.cls} colspan={cell.colspan} rowspan={cell.rowspan}>{cell.v}
              {#if cell.shot}<span class="shot">{cell.shot}</span>{/if}
            </td>
          {/each}</tr>
        {/each}</tbody>
      </table>
    </div>
    {#if sheet.truncated}<p class="preview-limit">Preview shows the first {sheet.rows.length} rows. Export includes all rows.</p>{/if}
    <div class="tabsx" role="group" aria-label="Preview sheets">
      {#each sheets as tab, i}<button aria-pressed={sheet === tab} onclick={() => { active = i; }}>{tab.tab}</button>{/each}
    </div>
  </div>
{/if}
