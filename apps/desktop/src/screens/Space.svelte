<script lang="ts">
  import { call } from '../lib/api';
  import Export from '../lib/Export.svelte';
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
  const categories = [
    'Images', 'Videos', 'Audio', 'Documents', 'Spreadsheets', 'Presentations', 'Archives', 'Code', 'Databases', 'Executables', 'Fonts', 'CAD', 'System', 'eBooks', 'Subtitles', 'Configs', 'Scripts', 'Data', 'Others',
  ];
  let root = $state('');
  let scan = $state<Scan | null>(null);
  let chosen = $state<string[]>([]);
  type Found = {
    matches: number;
    categories: { name: string; size: number; count: number }[];
    files: { path: string; size: number; level: string; category: string }[];
    unreadable: string[];
  };
  let found = $state<Found | null>(null);
  let filter = $state({
    name: '',
    extension: '',
    category: '',
    min_mb: null as number | null,
    max_mb: null as number | null,
    older_days: null as number | null,
    level: null as string | null,
    tag: '',
  });
  const listed = $derived(found?.files ?? scan?.largest ?? []);
  const folders = $derived((scan?.children ?? []).filter((c) => c.folder));

  async function search() {
    const result = await task.run(() => call<Found>('files', { root: scan!.root, ...filter }));
    found = result ?? null;
    chosen = [];
  }
  let plan = $state<Plan | null>(null);

  const blocks = $derived(treemap((scan?.children ?? []).filter((c) => c.size > 0).slice(0, 24)));
  const name = (path: string) => path.split(/[\\/]/).pop() ?? path;

  async function run(folder = root) {
    root = folder;
    const next = await task.run(() => call<Scan>('scan', { root: folder }));
    scan = next ?? null;
    found = null;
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
  {#if folders.length}
    <h2>{t('space.folders')}</h2>
      <ul class="ledger">
        {#each folders as folder (folder.path)}
          <li>
            <input type="checkbox" aria-label={folder.path} value={folder.path} disabled={folder.level === 'Protected'} bind:group={chosen} />
            <span class="path">{folder.path}</span>
            <span class="num">{size(folder.size)}</span>
            <span class="soft">{label('level', folder.level)}</span>
          </li>
        {/each}
      </ul>
  {/if}

  <h2>{t('space.find')}</h2>
  <form
    class="row"
    onsubmit={(e) => {
      e.preventDefault();
      search();
    }}
  >
    <label class="field">{t('filter.name')}<input bind:value={filter.name} /></label>
    <label class="field">{t('filter.extension')}<input bind:value={filter.extension} /></label>
    <label class="field">
      {t('filter.category')}
      <select bind:value={filter.category}>
        <option value="">{t('filter.any')}</option>
        {#each categories as name (name)}<option value={name}>{label('category', name)}</option>{/each}
      </select>
    </label>
    <label class="field">{t('filter.min')}<input type="number" min="0" bind:value={filter.min_mb} /></label>
    <label class="field">{t('filter.max')}<input type="number" min="0" bind:value={filter.max_mb} /></label>
    <label class="field">{t('rules.older')}<input type="number" min="0" bind:value={filter.older_days} /></label>
    <label class="field">
      {t('filter.level')}
      <select bind:value={filter.level}>
        <option value={null}>{t('filter.any')}</option>
        <option value="Review">{t('level.Review')}</option>
        <option value="Protected">{t('level.Protected')}</option>
      </select>
    </label>
    <label class="field">
      {t('filter.tag')}
      <select bind:value={filter.tag}>
        <option value="">{t('filter.any')}</option>
        <option value="screenshot">{t('tag.screenshot')}</option>
        <option value="meme">{t('tag.meme')}</option>
        <option value="large">{t('tag.large')}</option>
      </select>
    </label>
    <button style="align-self: end" disabled={task.busy}>{t('filter.search')}</button>
  </form>
  {#if found}
    <ul class="ledger">
      {#each [...found.categories].sort((a, b) => b.size - a.size) as total (total.name)}
        <li style="grid-template-columns: minmax(0, 1fr) 112px">
          <span>{label('category', total.name)} ({total.count})</span>
          <span class="num">
            {size(total.size)}
            <span class="share" style="width: {(100 * total.size) / Math.max(1, ...found.categories.map((c) => c.size))}%"></span>
          </span>
        </li>
      {/each}
    </ul>
  {/if}

  <h2>{found ? t('space.matches', { count: found.matches }) : t('space.largest')}</h2>
  <ul class="ledger">
    {#each listed as file (file.path)}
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
  <Export
    root={scan.root}
    reports={[
      { kind: 'files.csv', label: 'space.export_csv' },
      { kind: 'files.html', label: 'space.export_html' },
    ]}
  />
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
