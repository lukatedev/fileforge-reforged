<script lang="ts">
  import { call, notify } from './api';
  import Modal from './Modal.svelte';
  import Status from './Status.svelte';
  import { app, size, t, Task, type Key } from './state.svelte';

  export type Plan = {
    hash: string;
    items: { path: string; action: string; size: number; destination: string | null }[];
    commands: { id: string; targets: string[]; privileged: boolean; title?: string; explain?: string }[];
    freed: number;
    quarantined: number;
  };
  type Report = { freed: number; quarantined: number; outcomes: { path: string; status: string; why: string | null }[] };

  let { plan, onclose }: { plan: Plan; onclose: (applied: boolean) => void } = $props();

  const task = new Task();
  let report = $state<Report | null>(null);
  const groups: [string, Key][] = [
    ['delete', 'plan.delete'],
    ['quarantine', 'plan.quarantine'],
    ['move', 'plan.move'],
    ['copy', 'plan.copy'],
  ];
  const changes = $derived(plan.items.length + plan.commands.length);
  const problems = $derived(report?.outcomes.filter((o) => o.status !== 'done') ?? []);

  async function apply() {
    const result = await task.run(() => call<Report>('apply', { hash: plan.hash }));
    if (!result) return;
    report = result;
    if (app.settings?.notifications) await notify(t('done.notification'));
  }
</script>

<Modal title={report ? t('done.title') : t('plan.title')} onclose={() => onclose(!!report)}>
  {#if report}
    <p>{t('done.freed', { freed: size(report.freed), held: size(report.quarantined) })}</p>
    {#if problems.length}
      <p class="error">{t('done.problems', { count: problems.length })}</p>
      <ul>
        {#each problems as problem (problem.path)}<li class="path">{problem.path}: {problem.why}</li>{/each}
      </ul>
    {/if}
    <div class="row between">
      <button
        onclick={() => {
          onclose(true);
          app.screen = 'history';
        }}>{t('done.history')}</button
      >
      <button onclick={() => onclose(true)}>{t('common.close')}</button>
    </div>
  {:else}
    {#each groups as [action, title] (action)}
      {const items = $derived(plan.items.filter((i) => i.action === action))}
      {#if items.length}
        <h2>{t(title, { count: items.length })}</h2>
        <ul>
          {#each items as item (item.path)}
            <li class="path">{item.path}{item.destination ? ` → ${item.destination}` : ''} ({size(item.size)})</li>
          {/each}
        </ul>
      {/if}
    {/each}
    {#if plan.commands.length}
      <h2>{t('plan.commands')}</h2>
      <ul>
        {#each plan.commands as command (command.id)}
          <li class="path">
            {command.title ?? command.id}. {command.explain}
            {command.targets.join(', ')}
            {command.privileged ? `(${t('clean.admin')})` : ''}
          </li>
        {/each}
      </ul>
    {/if}
    {#if changes === 0}<p>{t('plan.empty')}</p>{/if}
    <p>{t('plan.freed', { size: size(plan.freed) })}</p>
    <p>{t('plan.held', { size: size(plan.quarantined) })}</p>
    <Status {task} stoppable />
    <div class="row between">
      <button onclick={() => onclose(false)}>{t('common.cancel')}</button>
      <button class="primary" disabled={task.busy || changes === 0} onclick={apply}>
        {#if plan.freed > 0}{t('plan.clean', { size: size(plan.freed) })}
        {:else if plan.items.every((i) => i.action === 'quarantine')}{t('plan.quarantine_button', { count: changes })}
        {:else}{t('plan.run', { count: changes })}{/if}
      </button>
    </div>
  {/if}
</Modal>
