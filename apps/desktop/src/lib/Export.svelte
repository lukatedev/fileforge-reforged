<script lang="ts">
  import { isTauri } from '@tauri-apps/api/core';
  import { call, pickSave } from './api';
  import Status from './Status.svelte';
  import { t, Task, type Key } from './state.svelte';

  let { reports, root = null }: { reports: { kind: string; label: Key }[]; root?: string | null } = $props();

  const task = new Task();
  let typed = $state('');
  let saved = $state('');

  async function save(kind: string) {
    // Without the desktop shell there is no save dialog, so the path is typed.
    const to = isTauri() ? await pickSave(`fileforge-${kind}`) : typed;
    if (to) saved = (await task.run(() => call<string>('export', { kind, to, root }))) ?? '';
  }
</script>

<div class="row">
  {#if !isTauri()}
    <label class="field">{t('history.path')}<input bind:value={typed} spellcheck="false" /></label>
  {/if}
  {#each reports as report (report.kind)}
    <button style="align-self: end" disabled={task.busy || (!isTauri() && !typed)} onclick={() => save(report.kind)}>
      {t(report.label)}
    </button>
  {/each}
</div>
<Status {task} />
{#if saved}<p role="status">{t('history.saved', { path: saved })}</p>{/if}
