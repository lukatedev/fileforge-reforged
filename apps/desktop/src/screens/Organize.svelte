<script lang="ts">
  import { call } from '../lib/api';
  import Folder from '../lib/Folder.svelte';
  import PlanDialog, { type Plan } from '../lib/Plan.svelte';
  import Status from '../lib/Status.svelte';
  import { app, label, saveSettings, size, t, Task } from '../lib/state.svelte';

  type Preview = Plan & { skipped: [string, string][] };
  type Rule = {
    name: string;
    enabled: boolean;
    when: Record<string, string | number | null>;
    set_category: string | null;
    move_to: string | null;
  };
  type Watch = { running: boolean; processed: number; error: string | null };

  const task = new Task();
  let source = $state('');
  let destination = $state('');
  let auto = $state(false);
  let previewed = $state<(Preview & { key: string }) | null>(null);
  // A preview of other folders is never shown or applied.
  const preview = $derived(previewed?.key === JSON.stringify([source, destination, auto]) ? previewed : null);
  let done = $state<{ plan: string; done: number; total: number } | null>(null);
  let restored = $state<number | null>(null);
  let empty = $state<Plan | null>(null);
  let rules = $state<Rule[]>([]);
  let watch = $state<Watch | null>(null);
  const blank = () => ({
    name: '',
    name_contains: '',
    name_matches: '',
    in_folder: '',
    category: '',
    tag: '',
    older_than_days: null as number | null,
    min_size_mb: null as number | null,
    max_size_mb: null as number | null,
    move_to: '',
    set_category: '',
  });
  let draft = $state(blank());
  let recursive = $state(false);

  task.run(async () => {
    rules = await call<Rule[]>('rules');
    watch = await call<Watch>('watch');
  });

  async function look() {
    done = null;
    restored = null;
    const key = JSON.stringify([source, destination, auto]);
    const result = await task.run(() => call<Preview>('organize.preview', { source, destination, auto }));
    previewed = result ? { ...result, key } : null;
    app.settings = await call('settings');
  }

  async function apply() {
    done = (await task.run(() => call<NonNullable<typeof done>>('organize.apply', { hash: preview!.hash, source, destination, auto }))) ?? null;
    previewed = null;
  }

  async function undo() {
    const result = await task.run(() => call<{ restored: number }>('undo', { plan: done!.plan }));
    restored = result?.restored ?? null;
    done = null;
  }

  async function saveRules(next: Rule[]) {
    rules = (await task.run(() => call<Rule[]>('rules.save', { rules: next }))) ?? rules;
  }

  function addRule(event: SubmitEvent) {
    event.preventDefault();
    const { name, move_to, set_category, ...conditions } = $state.snapshot(draft);
    const when = Object.fromEntries(Object.entries(conditions).map(([k, v]) => [k, v === '' ? null : v]));
    saveRules([...rules, { name, enabled: true, when, set_category: set_category || null, move_to: move_to || null }]);
    draft = blank();
  }

  async function setWatches(watches: NonNullable<typeof app.settings>['watches']) {
    await task.run(async () => {
      await saveSettings({ ...app.settings!, watches });
      watch = await call<Watch>('watch');
    });
  }
</script>

<form
  class="row"
  onsubmit={(e) => {
    e.preventDefault();
    look();
  }}
>
  <Folder label="org.source" bind:value={source} />
  <Folder label="org.destination" bind:value={destination} />
  <label class="row"><input type="checkbox" bind:checked={auto} />{t('org.auto')}</label>
  <button class={preview ? '' : 'primary'} disabled={!source || !destination || task.busy}>{t('org.preview')}</button>
  <button
    type="button"
    disabled={!source || task.busy}
    onclick={async () => (empty = (await task.run(() => call<Plan>('empty.plan', { root: source }))) ?? null)}
    >{t('org.empty')}</button
  >
</form>
<Status {task} stoppable />

{#if preview}
  <p>{t('org.moves', { count: preview.items.length })}</p>
  {#if preview.skipped.length}<p>{t('org.skipped', { count: preview.skipped.length })}</p>{/if}
  <ul class="ledger">
    {#each preview.items.slice(0, 500) as item (item.path)}
      <li style="grid-template-columns: minmax(0, 1fr) 112px">
        <span class="path">{item.path} → {item.destination ?? ''}</span>
        <span class="num">{size(item.size)}</span>
      </li>
    {/each}
  </ul>
  <div>
    <button class="primary" disabled={!preview.items.length || task.busy} onclick={apply}>
      {t(app.settings?.mode === 'Copy' ? 'org.copy' : 'org.apply', { count: preview.items.length })}
    </button>
  </div>
{/if}
{#if done}
  <p class="row" role="status">
    {t('org.done', { done: done.done, total: done.total })}
    <button onclick={undo}>{t('org.undo')}</button>
  </p>
{/if}
{#if restored !== null}<p role="status">{t('org.undone', { count: restored })}</p>{/if}

<h2>{t('rules.title')}</h2>
{#if !rules.length}<p class="soft">{t('rules.none')}</p>{/if}
<ul class="ledger">
  {#each rules as rule, i (i)}
    <li style="grid-template-columns: auto minmax(0, 1fr) auto">
      <input
        type="checkbox"
        aria-label={rule.name}
        checked={rule.enabled}
        onchange={() => saveRules(rules.map((r, n) => (n === i ? { ...r, enabled: !r.enabled } : r)))}
      />
      <span>
        {rule.name} → {rule.move_to ?? rule.set_category}
        <span class="soft">{Object.entries(rule.when).filter(([, v]) => v !== null).map(([k, v]) => `${label('when', k)}: ${v}`).join(', ')}</span>
      </span>
      <button onclick={() => saveRules(rules.filter((_, n) => n !== i))}>{t('rules.remove')}</button>
    </li>
  {/each}
</ul>
<form class="row" onsubmit={addRule}>
  <label class="field">{t('rules.name')}<input bind:value={draft.name} required /></label>
  <label class="field">{t('when.name_contains')}<input bind:value={draft.name_contains} /></label>
  <label class="field">{t('when.name_matches')}<input bind:value={draft.name_matches} /></label>
  <label class="field">{t('when.in_folder')}<input bind:value={draft.in_folder} /></label>
  <label class="field">{t('when.category')}<input bind:value={draft.category} /></label>
  <label class="field">
    {t('when.tag')}
    <select bind:value={draft.tag}>
      <option value="">{t('filter.any')}</option>
      <option value="screenshot">{t('tag.screenshot')}</option>
      <option value="meme">{t('tag.meme')}</option>
      <option value="large">{t('tag.large')}</option>
    </select>
  </label>
  <label class="field">{t('when.older_than_days')}<input type="number" min="0" bind:value={draft.older_than_days} /></label>
  <label class="field">{t('when.min_size_mb')}<input type="number" min="0" bind:value={draft.min_size_mb} /></label>
  <label class="field">{t('when.max_size_mb')}<input type="number" min="0" bind:value={draft.max_size_mb} /></label>
  <label class="field">{t('rules.folder')}<input bind:value={draft.move_to} required={!draft.set_category} /></label>
  <label class="field">{t('rules.set_category')}<input bind:value={draft.set_category} /></label>
  <button style="align-self: end">{t('rules.add')}</button>
</form>

<h2>{t('watch.title')}</h2>
{#if !app.settings?.watches.length}
  <p class="soft">{t('watch.none')}</p>
{:else}
  <p class="row" role="status">
    {watch?.running ? t('watch.running', { count: watch.processed }) : t('watch.stopped')}
    {#if watch?.running}
      <button onclick={async () => (watch = await call<Watch>('watch.stop'))}>{t('watch.stop')}</button>
    {:else}
      <button onclick={async () => (watch = await call<Watch>('watch.start'))}>{t('watch.start')}</button>
    {/if}
  </p>
  {#if watch?.error}<p class="error">{watch.error}</p>{/if}
{/if}
<ul class="ledger">
  {#each app.settings?.watches ?? [] as entry, i (entry.folder)}
    <li style="grid-template-columns: minmax(0, 1fr) auto">
      <span class="path">{entry.folder} → {entry.destination}</span>
      <button onclick={() => setWatches(app.settings!.watches.filter((_, n) => n !== i))}>{t('rules.remove')}</button>
    </li>
  {/each}
</ul>
<div class="row">
  <button
    disabled={!source || !destination}
    onclick={() => setWatches([...app.settings!.watches, { folder: source, destination, recursive }])}
    >{t('watch.add')}</button
  >
  <label class="row"><input type="checkbox" bind:checked={recursive} />{t('watch.recursive')}</label>
</div>

{#if empty}
  <PlanDialog plan={empty} onclose={() => (empty = null)} />
{/if}
