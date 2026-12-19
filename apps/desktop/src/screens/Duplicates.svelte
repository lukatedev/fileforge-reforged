<script lang="ts">
  import { call } from '../lib/api';
  import Folder from '../lib/Folder.svelte';
  import PlanDialog, { type Plan } from '../lib/Plan.svelte';
  import Status from '../lib/Status.svelte';
  import { size, t, Task } from '../lib/state.svelte';

  type Found = {
    groups: { size: number; reclaimable: number; files: { path: string; keep: boolean }[] }[];
    cancelled: boolean;
  };
  const task = new Task();
  let root = $state('');
  let found = $state<Found | null>(null);
  let plan = $state<Plan | null>(null);
  let saveAs = $state('');
  let saved = $state('');

  async function find() {
    found = (await task.run(() => call<Found>('duplicates', { root }))) ?? null;
  }
</script>

<form
  class="row"
  onsubmit={(e) => {
    e.preventDefault();
    find();
  }}
>
  <Folder label="dup.folder" bind:value={root} />
  <button class={found ? '' : 'primary'} disabled={!root || task.busy} style="align-self: end">{t('dup.find')}</button>
</form>
<Status {task} stoppable />

{#if !found}
  {#if !task.busy}<p>{t('dup.empty')}</p>{/if}
{:else}
  {#if found.cancelled}<p role="status">{t('common.stopped')}</p>{/if}
  {#if !found.groups.length}<p>{t('dup.none')}</p>{/if}
  {#each found.groups as group (group.files[0].path)}
    <h2>
      {t('dup.group', { count: group.files.length, size: size(group.size), saving: size(group.reclaimable) })}
    </h2>
    <ul class="ledger">
      {#each group.files as file (file.path)}
        <li style="grid-template-columns: minmax(0, 1fr) 80px">
          <span class="path">{file.path}</span>
          <span class="soft">{file.keep ? t('dup.keep') : ''}</span>
        </li>
      {/each}
    </ul>
  {/each}
  {#if found.groups.length}
    <div class="row">
      <button
        class="primary"
        onclick={async () => (plan = (await task.run(() => call<Plan>('duplicates.plan'))) ?? null)}
        >{t('dup.review')}</button
      >
    </div>
    <form
      class="row"
      onsubmit={async (e) => {
        e.preventDefault();
        saved = (await task.run(() => call<string>('export', { kind: 'duplicates.csv', to: saveAs }))) ?? '';
      }}
    >
      <label class="field">{t('history.path')}<input bind:value={saveAs} spellcheck="false" /></label>
      <button disabled={!saveAs} style="align-self: end">{t('dup.export')}</button>
    </form>
    {#if saved}<p role="status">{t('history.saved', { path: saved })}</p>{/if}
  {/if}
{/if}

{#if plan}
  <PlanDialog
    {plan}
    onclose={(applied) => {
      plan = null;
      if (applied) find();
    }}
  />
{/if}
