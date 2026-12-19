<script lang="ts" module>
  export type Finding = {
    id: number;
    area: string;
    path: string;
    size: number;
    level: 'Safe' | 'Review' | 'Protected';
    title: string | null;
    explain: string | null;
    regenerate: string | null;
    reason: string | null;
    blocked: string | null;
  };
  type SystemAction = { id: string; targets: string[]; privileged: boolean; title: string | null; explain: string | null };
  type Result = { findings: Finding[]; actions: SystemAction[]; cancelled: boolean };

  // Kept while moving between screens.
  const task = new Task();
  let result = $state<Result | null>(null);
  let chosen = $state<number[]>([]);
  let commands = $state<string[]>([]);
</script>

<script lang="ts">
  import { call } from '../lib/api';
  import Modal from '../lib/Modal.svelte';
  import PlanDialog, { type Plan } from '../lib/Plan.svelte';
  import Status from '../lib/Status.svelte';
  import { app, label, size, t, Task } from '../lib/state.svelte';

  type Advice = { verdict: string; confidence: number; reasons: string[] };
  type Opinion = { id: number; verdict: string; reason: string };

  let open = $state<Finding | null>(null);
  let plan = $state<Plan | null>(null);
  let advice = $state<Advice | null>(null);
  let preview = $state<string | null>(null);
  let opinions = $state<Opinion[]>([]);
  let usage = $state<[number, number] | null>(null);
  let aiEnabled = $state(false);
  const aiTask = new Task();

  call<{ settings: { enabled: boolean } }>('ai').then((ai) => (aiEnabled = ai.settings.enabled));

  let search = $state('');
  let level = $state('');
  const shown = $derived(
    result?.findings.filter(
      (f) => (!level || f.level === level) && `${f.title} ${f.path}`.toLowerCase().includes(search.toLowerCase()),
    ) ?? [],
  );
  const areas = $derived([...new Set(shown.map((f) => f.area))]);
  const selected = $derived(result?.findings.filter((f) => chosen.includes(f.id)) ?? []);
  const largest = $derived(Math.max(1, ...(result?.findings.map((f) => f.size) ?? [])));

  async function analyze() {
    const found = await task.run(() => call<Result>('analyze'));
    if (!found) return;
    result = found;
    chosen = found.findings.filter((f) => f.level === 'Safe' && !f.blocked).map((f) => f.id);
    commands = [];
    opinions = [];
  }

  async function review() {
    plan = (await task.run(() => call<Plan>('plan', { ids: chosen, actions: commands }))) ?? null;
  }

  async function askLocal(finding: Finding) {
    advice = (await aiTask.run(() => call<Advice>('explain', { path: finding.path }))) ?? null;
  }

  async function askExternal() {
    const ids = result!.findings.filter((f) => f.level === 'Review').map((f) => f.id);
    const shown = await aiTask.run(() => call<{ preview: string }>('ai.preview', { ids }));
    preview = shown?.preview ?? null;
  }

  async function send() {
    const answer = await aiTask.run(() => call<{ opinions: Opinion[]; usage: [number, number] | null }>('ai.send'));
    preview = null;
    if (!answer) return;
    opinions = answer.opinions;
    usage = answer.usage;
    // Advice may only take a tick away.
    const doubted = opinions.filter((o) => o.verdict !== 'clean').map((o) => o.id);
    chosen = chosen.filter((id) => !doubted.includes(id));
  }
</script>

<p class="soft">{t('clean.intro')}</p>
<div class="row">
  <button class={result ? '' : 'primary'} disabled={task.busy} onclick={analyze}>{t('clean.analyze')}</button>
  {#if result && aiEnabled}
    <button disabled={aiTask.busy} onclick={askExternal}>{t('clean.ai')}</button>
  {/if}
</div>
<Status {task} stoppable />
<Status task={aiTask} stoppable />
{#if usage}<p class="soft">{t('clean.ai.usage', { input: usage[0], output: usage[1] })}</p>{/if}

{#if !result}
  {#if !task.busy}<p>{t('clean.empty')}</p>{/if}
{:else}
  {#if result.cancelled}<p role="status">{t('common.stopped')}</p>{/if}
  {#if !result.findings.length && !result.actions.length}<p>{t('clean.none')}</p>{/if}
  {#if result.findings.length}
    <div class="row">
      <label class="field">{t('clean.search')}<input type="search" bind:value={search} /></label>
      <label class="field">
        {t('filter.level')}
        <select bind:value={level}>
          <option value="">{t('filter.any')}</option>
          {#each ['Safe', 'Review', 'Protected'] as name (name)}<option value={name}>{label('level', name)}</option>{/each}
        </select>
      </label>
    </div>
  {/if}
  {#each areas as area (area)}
    <section aria-label={label('area', area)}>
      <h2>{label('area', area)}</h2>
      <ul class="ledger">
        {#each shown.filter((f) => f.area === area) as finding (finding.id)}
          <li>
            <input
              type="checkbox"
              aria-label="{finding.title} {finding.path}"
              value={finding.id}
              disabled={finding.level === 'Protected' || !!finding.blocked}
              bind:group={chosen}
            />
            <div>
              <div>{finding.title} · <span class="soft">{label('level', finding.level)}</span></div>
              <div class="soft path">{finding.path}</div>
              {#if finding.blocked}<div>{t('clean.close_app', { app: finding.blocked })}</div>{/if}
              {#each opinions.filter((o) => o.id === finding.id) as opinion (opinion.id)}
                <div>{t('clean.ai.opinion', { verdict: label('verdict', opinion.verdict), reason: opinion.reason })}</div>
              {/each}
            </div>
            <span class="num">
              {size(finding.size)}
              <span class="share" style="width: {(100 * finding.size) / largest}%"></span>
            </span>
            <button
              aria-label="{t('common.details')}: {finding.path}"
              onclick={() => {
                open = finding;
                advice = null;
              }}>{t('common.details')}</button
            >
          </li>
        {/each}
      </ul>
    </section>
  {/each}

  {#if result.actions.length}
    <section aria-label={t('clean.actions')}>
      <h2>{t('clean.actions')}</h2>
      <p class="soft">{t('clean.actions.note')}</p>
      <ul class="ledger">
        {#each result.actions as action (action.id)}
          <li style="grid-template-columns: auto minmax(0, 1fr)">
            <input type="checkbox" id="action-{action.id}" value={action.id} bind:group={commands} />
            <label for="action-{action.id}">
              {action.title ?? action.id}
              <span class="soft path">
                {action.explain}
                {action.targets.join(', ')}
                {action.privileged ? `· ${t('clean.admin')}` : ''}
              </span>
            </label>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <div class="row between bar">
    <span>{t('clean.selected', { count: selected.length, size: size(selected.reduce((n, f) => n + f.size, 0)) })}</span>
    <button class="primary" disabled={task.busy || (!selected.length && !commands.length)} onclick={review}>
      {t('clean.review')}
    </button>
  </div>
{/if}

{#if open}
  <Modal title={open.title ?? open.path} onclose={() => (open = null)}>
    <p class="path">{open.path}</p>
    <p>{label('level', open.level)} · {size(open.size)}</p>
    <p>{open.explain}</p>
    {#if open.regenerate}<p>{t('clean.again', { text: open.regenerate })}</p>{/if}
    {#if open.reason}<p>{t('clean.why', { reason: open.reason })}</p>{/if}
    <h2>{t('clean.advisor')}</h2>
    {#if advice}
      <p>
        {t('clean.advisor.result', {
          verdict: label('verdict', advice.verdict),
          confidence: Math.round(advice.confidence * 100),
        })}
      </p>
      <p class="soft">{advice.reasons.join(', ')}</p>
    {:else}
      <button onclick={() => askLocal(open!)}>{t('clean.advisor.run')}</button>
    {/if}
    <Status task={aiTask} />
    <div class="row between">
      <button onclick={() => navigator.clipboard.writeText(open!.path)}>{t('common.copy')}</button>
      <button onclick={() => (open = null)}>{t('common.close')}</button>
    </div>
  </Modal>
{/if}

{#if preview}
  <Modal title={t('clean.ai.preview')} onclose={() => (preview = null)}>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex: a scrollable region needs keyboard access -->
    <pre tabindex="0">{preview}</pre>
    <Status task={aiTask} stoppable />
    <div class="row between">
      <button onclick={() => (preview = null)}>{t('common.cancel')}</button>
      <button class="primary" disabled={aiTask.busy} onclick={send}>{t('clean.ai.send')}</button>
    </div>
  </Modal>
{/if}

{#if plan}
  <PlanDialog
    {plan}
    onclose={(applied) => {
      plan = null;
      if (applied && app.screen === 'clean') analyze();
    }}
  />
{/if}

<style>
  .bar {
    position: sticky;
    bottom: 0;
    background: var(--bg);
    border-top: 1px solid var(--line);
    padding: 12px 0;
  }
</style>
