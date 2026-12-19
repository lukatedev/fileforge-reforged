<script lang="ts">
  import { isTauri } from '@tauri-apps/api/core';
  import { call } from '../lib/api';
  import Status from '../lib/Status.svelte';
  import { size, t, Task } from '../lib/state.svelte';

  type Entry = { id: string; name: string; enabled: boolean };
  type Program = { name: string; version: string; size: number | null; uninstall: string };

  const task = new Task();
  let tab = $state<'startup' | 'programs'>('startup');
  let entries = $state<Entry[] | null>(null);
  let programs = $state<Program[] | null>(null);
  let search = $state('');
  let command = $state('');
  const windows = navigator.userAgent.includes('Windows');

  task.run(async () => (entries = await call<Entry[]>('startup')));

  async function show(next: typeof tab) {
    tab = next;
    if (next === 'programs' && !programs) {
      await task.run(async () => (programs = await call<Program[]>('programs')));
    }
  }

  const shown = $derived(
    (programs ?? []).filter((p) => p.name.toLowerCase().includes(search.toLowerCase())).slice(0, 300),
  );
</script>

<div class="row">
  <button aria-pressed={tab === 'startup'} onclick={() => show('startup')}>{t('system.startup')}</button>
  <button aria-pressed={tab === 'programs'} onclick={() => show('programs')}>{t('system.programs')}</button>
</div>
<Status {task} />

{#if tab === 'startup' && entries}
  {#if !entries.length}<p>{t('startup.none')}</p>{/if}
  <ul class="ledger">
    {#each entries as entry (entry.id)}
      <li style="grid-template-columns: minmax(0, 1fr) 80px auto">
        <span class="path">{entry.name}</span>
        <span class="soft">{entry.enabled ? t('startup.on') : ''}</span>
        <button
          aria-label="{t(entry.enabled ? 'startup.disable' : 'startup.enable')}: {entry.name}"
          onclick={() =>
            task.run(async () => (entries = await call<Entry[]>('startup.set', { id: entry.id, enabled: !entry.enabled })))}
        >
          {t(entry.enabled ? 'startup.disable' : 'startup.enable')}
        </button>
      </li>
    {/each}
  </ul>
{:else if tab === 'programs' && programs}
  <label class="field">{t('programs.search')}<input bind:value={search} /></label>
  {#if command}<p role="status" class="path">{t('programs.command', { command })}</p>{/if}
  {#if !shown.length}<p>{t('programs.none')}</p>{/if}
  <ul class="ledger">
    {#each shown as program, i (i)}
      <li style="grid-template-columns: minmax(0, 1fr) 112px auto">
        <span class="path">{program.name} <span class="soft">{program.version}</span></span>
        <span class="num">{program.size === null ? '' : size(program.size)}</span>
        <button
          aria-label="{t('programs.uninstall')}: {program.name}"
          onclick={() => {
            if (windows && isTauri()) task.run(() => call('programs.uninstall', { name: program.name }));
            else command = program.uninstall;
          }}>{t('programs.uninstall')}</button
        >
      </li>
    {/each}
  </ul>
{/if}
