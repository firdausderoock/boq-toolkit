<script lang="ts">
  import { onMount } from 'svelte';
  import type { Item } from './bridge';
  import type { MapRow } from './flow';

  type Patch = Pick<MapRow, 'boq_items' | 'url' | 'text'>;
  let { row, spec, items, save, close }: { row: MapRow; spec: string; items: Item[]; save: (p: Patch) => void; close: () => void } = $props();
  let dialog: HTMLDialogElement;
  let selected = $state<number[]>([]);
  let url = $state('');
  let text = $state('');
  onMount(() => {
    selected = [...row.boq_items];
    url = row.url ?? '';
    text = row.text ?? '';
    dialog.showModal();
  });
</script>

<dialog bind:this={dialog} onclose={close} aria-labelledby="source-title">
  <form onsubmit={(e) => {
    e.preventDefault();
    save({ boq_items: [...selected].sort((a, b) => a - b), url: url.trim() || null, text: text.trim() || null });
    dialog.close();
  }}>
    <h2 id="source-title">{row.no} · {row.komponen}</h2>
    {#if spec}<p class="sub">{spec}</p>{/if}
    <fieldset class="items">
      <legend>BoQ item(s)</legend>
      <div class="item-list">
        {#each items as item, i}
          <label class="item"><input type="checkbox" value={i + 1} bind:group={selected}>
            <span><strong>No. {i + 1} · {item.part_no}</strong> · {item.description}
              {#if row.suggested.includes(i + 1)} <span class="warn">· Suggested</span>{/if}</span>
          </label>
        {/each}
      </div>
    </fieldset>
    <label class="field">URL<input type="url" bind:value={url} maxlength="4096"></label>
    <label class="field">Text<textarea bind:value={text} maxlength="4096" rows="2"></textarea></label>
    <div class="foot"><button type="button" class="btn g" onclick={() => dialog.close()}>Cancel</button><button class="btn">Save source</button></div>
  </form>
</dialog>
