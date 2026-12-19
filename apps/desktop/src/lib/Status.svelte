<script lang="ts">
  import { call } from './api';
  import { t, type Task } from './state.svelte';

  let { task, stoppable = false }: { task: Task; stoppable?: boolean } = $props();
</script>

<div aria-live="polite">
  {#if task.busy}
    <p class="row">
      {t('common.working')}
      {#if stoppable}<button onclick={() => call('cancel')}>{t('common.stop')}</button>{/if}
    </p>
  {/if}
  {#if task.error}<p class="error" role="alert">{t('common.error', { error: task.error })}</p>{/if}
</div>
