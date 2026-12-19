<script lang="ts">
  import { isTauri } from '@tauri-apps/api/core';
  import { pickFolder } from './api';
  import { app, t, type Key } from './state.svelte';

  let { label, value = $bindable('') }: { label: Key; value: string } = $props();
  const id = $props.id();
</script>

<div class="field">
  <label for={id}>{t(label)}</label>
  <div class="row">
    <input {id} style="flex: 1; min-width: 0" bind:value list="{id}-recent" spellcheck="false" />
    {#if isTauri()}
      <button onclick={async () => (value = (await pickFolder()) ?? value)}>{t('common.browse')}</button>
    {/if}
  </div>
  <datalist id="{id}-recent">
    {#each app.settings?.recent ?? [] as folder (folder)}<option value={folder}></option>{/each}
  </datalist>
</div>
