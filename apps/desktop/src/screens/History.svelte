<script lang="ts">
  import { call } from '../lib/api';
  import Modal from '../lib/Modal.svelte';
  import Status from '../lib/Status.svelte';
  import { label, size, t, Task, when } from '../lib/state.svelte';

  type Entry = {
    id: number;
    action: string;
    state: string;
    source: string;
    size: number;
    time: number;
    detail: string | null;
    restorable: boolean;
    expired: boolean;
  };
  const task = new Task();
  let entries = $state<Entry[] | null>(null);
  let saveAs = $state('');
  let saved = $state('');
  let confirming = $state(false);
  const old = $derived(entries?.filter((e) => e.expired) ?? []);

  const load = () => task.run(async () => (entries = await call<Entry[]>('history')));
  load();

  async function restore(id: number) {
    await task.run(() => call('restore', { id, to: null }));
    const error = task.error;
    await load();
    task.error = error;
  }
</script>

<Status {task} />
{#if entries}
  {#if !entries.length}<p>{t('history.empty')}</p>{/if}
  <ul class="ledger">
    {#each entries as entry (entry.id)}
      <li style="grid-template-columns: minmax(0, 1fr) 112px 112px">
        <div>
          <div class="path">{entry.source}</div>
          <div class="soft">
            {label('action', entry.action)} · {label('state', entry.state)} · {when(entry.time)}
            {entry.detail ?? ''}
          </div>
        </div>
        <span class="num">{size(entry.size)}</span>
        {#if entry.restorable}
          <button aria-label="{t('history.restore')}: {entry.source}" onclick={() => restore(entry.id)}>
            {t('history.restore')}
          </button>
        {:else}<span></span>{/if}
      </li>
    {/each}
  </ul>
  {#if old.length}
    <div><button onclick={() => (confirming = true)}>{t('history.purge', { count: old.length })}</button></div>
  {/if}
  {#if entries.length}
    <form
      class="row"
      onsubmit={async (e) => {
        e.preventDefault();
        saved = (await task.run(() => call<string>('export', { kind: 'history.csv', to: saveAs }))) ?? '';
      }}
    >
      <label class="field">{t('history.path')}<input bind:value={saveAs} spellcheck="false" /></label>
      <button disabled={!saveAs} style="align-self: end">{t('history.export')}</button>
    </form>
    {#if saved}<p role="status">{t('history.saved', { path: saved })}</p>{/if}
  {/if}
{/if}

{#if confirming}
  <Modal title={t('history.purge', { count: old.length })} onclose={() => (confirming = false)}>
    <p>{t('history.purge.confirm')}</p>
    <ul>
      {#each old as entry (entry.id)}<li class="path">{entry.source} ({size(entry.size)})</li>{/each}
    </ul>
    <div class="row between">
      <button onclick={() => (confirming = false)}>{t('common.cancel')}</button>
      <button
        class="primary"
        onclick={async () => {
          await task.run(() => call('purge', { ids: old.map((e) => e.id) }));
          confirming = false;
          await load();
        }}>{t('history.purge', { count: old.length })}</button
      >
    </div>
  </Modal>
{/if}
