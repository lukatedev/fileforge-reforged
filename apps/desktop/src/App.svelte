<script lang="ts">
  import { call } from './lib/api';
  import { app, locale, screens, t, type Settings } from './lib/state.svelte';
  import Clean from './screens/Clean.svelte';
  import Duplicates from './screens/Duplicates.svelte';
  import History from './screens/History.svelte';
  import Organize from './screens/Organize.svelte';
  import Preferences from './screens/Settings.svelte';
  import Space from './screens/Space.svelte';
  import Summary from './screens/Summary.svelte';
  import System from './screens/System.svelte';

  const views = {
    summary: Summary,
    clean: Clean,
    space: Space,
    duplicates: Duplicates,
    organize: Organize,
    system: System,
    history: History,
    settings: Preferences,
  };
  const View = $derived(views[app.screen]);
  let failed = $state('');

  call<Settings>('settings')
    .then((settings) => {
      app.settings = settings;
    })
    .catch((e) => (failed = String(e.message ?? e)));

  const dark = matchMedia('(prefers-color-scheme: dark)');
  let systemDark = $state(dark.matches);
  dark.addEventListener('change', (e) => (systemDark = e.matches));

  $effect(() => {
    const theme = app.settings?.theme ?? 'System';
    document.documentElement.dataset.theme = (theme === 'System' ? systemDark : theme === 'Dark') ? 'dark' : 'light';
    document.documentElement.lang = locale();
  });

  function shortcut(event: KeyboardEvent) {
    if (!(event.ctrlKey || event.metaKey)) return;
    const screen = event.key === ',' ? 'settings' : screens[Number(event.key) - 1];
    if (screen) {
      event.preventDefault();
      app.screen = screen;
    }
  }
</script>

<svelte:window onkeydown={shortcut} />

<header>
  <span class="name">FileForge Reforged</span>
  <nav aria-label={t('nav.label')}>
    {#each screens as screen (screen)}
      <button aria-current={app.screen === screen ? 'page' : undefined} onclick={() => (app.screen = screen)}>
        {t(`nav.${screen}`)}
      </button>
    {/each}
  </nav>
</header>

<main>
  {#if failed}
    <p class="error" role="alert">{t('common.error', { error: failed })}</p>
  {:else if app.settings}
    <h1>{t(`nav.${app.screen}`)}</h1>
    <View />
  {/if}
</main>

<style>
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 24px;
    padding: 8px 24px;
    border-bottom: 1px solid var(--line);
  }
  .name {
    font-weight: 500;
  }
  nav {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  nav button {
    border: 0;
    background: none;
    padding: 6px 8px;
  }
  nav button[aria-current='page'] {
    box-shadow: inset 0 -2px var(--accent);
    border-radius: 0;
    font-weight: 500;
  }
  main {
    max-width: 1100px;
    margin: 0 auto;
    padding: 24px;
    display: grid;
    gap: 12px;
  }
</style>
