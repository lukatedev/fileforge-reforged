<script lang="ts">
  import { call } from '../lib/api';
  import Status from '../lib/Status.svelte';
  import { app, size, t, Task, when } from '../lib/state.svelte';

  type Summary = {
    disks: { mount: string; total: number; free: number }[];
    last: { time: number; safe: number; count: number } | null;
  };
  const task = new Task();
  let summary = $state<Summary | null>(null);
  task.run(() => call<Summary>('summary')).then((s) => (summary = s ?? null));
</script>

<p class="soft">{t('summary.promise')}</p>
<Status {task} />
{#if summary}
  <p>
    {summary.last
      ? t('summary.last', { when: when(summary.last.time), count: summary.last.count, size: size(summary.last.safe) })
      : t('summary.never')}
  </p>
  <div><button class="primary" onclick={() => (app.screen = 'clean')}>{t('summary.analyze')}</button></div>
  <h2>{t('summary.disks')}</h2>
  <ul class="ledger">
    {#each summary.disks as disk (disk.mount)}
      <li style="grid-template-columns: minmax(0, 1fr) 240px">
        <span class="path">{disk.mount}</span>
        <span class="num">
          {t('summary.free', { free: size(disk.free), total: size(disk.total) })}
          <span class="share" style="width: {(100 * (disk.total - disk.free)) / disk.total}%"></span>
        </span>
      </li>
    {/each}
  </ul>
{/if}
