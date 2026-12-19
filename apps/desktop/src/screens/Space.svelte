<script lang="ts">
  import { call } from '../lib/api';
  import Folder from '../lib/Folder.svelte';
  import PlanDialog, { type Plan } from '../lib/Plan.svelte';
  import Status from '../lib/Status.svelte';
  import { label, size, t, Task } from '../lib/state.svelte';
  import { treemap } from '../lib/treemap';

  type Entry = { path: string; size: number; level: string; folder: boolean };
  type Scan = {
    root: string;
    size: number;
    files: number;
    children: Entry[];
    largest: Entry[];
    unreadable: string[];
    cancelled: boolean;
  };
  const task = new Task();
  let root = $state('');
  let scan = $state<Scan | null>(null);
  let chosen = $state<string[]>([]);
  let plan = $state<Plan | null>(null);

  const blocks = $derived(treemap((scan?.children ?? []).filter((c) => c.size > 0).slice(0, 24)));
  const name = (path: string) => path.split(/[\\/]/).pop() ?? path;

  async function run(folder = root) {
    root = folder;
    const found = await task.run(() => call<Scan>('scan', { root: folder }));
    scan = found ?? null;
    chosen = [];
  }
</script>

<form
  class="row"
  onsubmit={(e) => {
    e.preventDefault();
    run();
  }}
>
  <Folder label="space.folder" bind:value={root} />
  <button class={scan ? '' : 'primary'} disabled={!root || task.busy} style="align-self: end">{t('space.scan')}</button>
</form>
<Status {task} stoppable />

{#if !scan}
  {#if !task.busy}<p>{t('space.empty')}</p>{/if}
{:else}
  {#if scan.cancelled}<p role="status">{t('common.stopped')}</p>{/if}
  <div class="row between">
    <p>{t('space.total', { size: size(scan.size), files: scan.files })}</p>
    <button onclick={() => run(scan!.root.replace(/[\\/][^\\/]+[\\/]?$/, '') || '/')}>{t('space.up')}</button>
  </div>
  {#if !scan.children.length}<p>{t('space.nothing')}</p>{/if}
  <div class="map" role="group" aria-label={t('space.map')}>
    {#each blocks as block, i (block.item.path)}
      <button
        style="left: {block.x}%; top: {block.y}%; width: {block.w}%; height: {block.h}%; background: var(--map-{i % 6})"
        title="{block.item.path} · {size(block.item.size)}"
        aria-label={block.w > 9 && block.h > 14 ? undefined : `${name(block.item.path)} ${size(block.item.size)}`}
        disabled={!block.item.folder}
        onclick={() => run(block.item.path)}
      >
        {#if block.w > 9 && block.h > 14}<span>{name(block.item.path)}</span><span>{size(block.item.size)}</span>{/if}
      </button>
    {/each}
  </div>
  {#if scan.unreadable.length}<p>{t('common.unreadable', { count: scan.unreadable.length })}</p>{/if}
  <h2>{t('space.largest')}</h2>
  <ul class="ledger">
    {#each scan.largest as file (file.path)}
      <li>
        <input
          type="checkbox"
          aria-label={file.path}
          value={file.path}
          disabled={file.level === 'Protected'}
          bind:group={chosen}
        />
        <span class="path">{file.path}</span>
        <span class="num">{size(file.size)}</span>
        <span class="soft">{label('level', file.level)}</span>
      </li>
    {/each}
  </ul>
  <div>
    <button
      disabled={!chosen.length}
      onclick={async () => (plan = (await task.run(() => call<Plan>('scan.plan', { paths: chosen }))) ?? null)}
      >{t('space.quarantine')}</button
    >
  </div>
{/if}

{#if plan}
  <PlanDialog
    {plan}
    onclose={(applied) => {
      plan = null;
      if (applied) run(scan!.root);
    }}
  />
{/if}

<style>
  .map {
    position: relative;
    height: 320px;
    --map-0: #9fd0c7;
    --map-1: #e6c591;
    --map-2: #b7c8ea;
    --map-3: #e0b6c8;
    --map-4: #c6d39a;
    --map-5: #d0c2e6;
  }
  .map button {
    position: absolute;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    overflow: hidden;
    padding: 4px 8px;
    min-height: 0;
    color: #141415;
    border: 1px solid var(--bg);
    border-radius: 4px;
    white-space: nowrap;
  }
  .map button:disabled {
    color: #141415;
    border-style: solid;
  }
  .map button:hover:not(:disabled) {
    background: var(--raised);
    filter: brightness(1.06);
  }
</style>
