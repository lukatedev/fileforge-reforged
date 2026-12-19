<script lang="ts">
  import { call } from '../lib/api';
  import Export from '../lib/Export.svelte';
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
  let keep = $state<string[]>([]);

  async function find() {
    found = (await task.run(() => call<Found>('duplicates', { root }))) ?? null;
    keep = found?.groups.map((g) => g.files.find((f) => f.keep)!.path) ?? [];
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
  {#each found.groups as group, i (group.files[0].path)}
    <h2>
      {t('dup.group', { count: group.files.length, size: size(group.size), saving: size(group.reclaimable) })}
    </h2>
    <ul class="ledger">
      {#each group.files as file (file.path)}
        <li style="grid-template-columns: auto minmax(0, 1fr) 80px">
          <input type="radio" name="keep-{i}" aria-label="{t('dup.keep_this')}: {file.path}" value={file.path} bind:group={keep[i]} />
          <span class="path">{file.path}</span>
          <span class="soft">{keep[i] === file.path ? t('dup.keep') : ''}</span>
        </li>
      {/each}
    </ul>
  {/each}
  {#if found.groups.length}
    <div class="row">
      <button
        class="primary"
        onclick={async () => (plan = (await task.run(() => call<Plan>('duplicates.plan', { keep }))) ?? null)}
        >{t('dup.review')}</button
      >
    </div>
    <Export reports={[{ kind: 'duplicates.csv', label: 'dup.export' }]} />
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
