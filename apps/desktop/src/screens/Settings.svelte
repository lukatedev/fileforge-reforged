<script lang="ts">
  import { isTauri } from '@tauri-apps/api/core';
  import { call, pickFile, pickSave } from '../lib/api';
  import Folder from '../lib/Folder.svelte';
  import Status from '../lib/Status.svelte';
  import { app, saveSettings, t, Task, type Settings } from '../lib/state.svelte';

  type Ai = {
    settings: {
      enabled: boolean;
      provider: 'Anthropic' | 'OpenAi';
      url: string;
      model: string;
      additions: string;
      skills: string[];
      max_items: number;
      max_tokens: number;
    };
    base: string;
    skills: { name: string; description: string; body: string }[];
    hasKey: boolean;
    keyError: string | null;
  };

  const task = new Task();
  let draft = $state<Settings>($state.snapshot(app.settings!));
  let excluded = $state(app.settings!.exclusions.paths.join('\n'));
  let saved = $state(false);
  let profiles = $state<string[]>([]);
  let profile = $state('');
  let profileFile = $state('');

  async function exportProfile(name: string) {
    const to = isTauri() ? await pickSave(`${name}.json`) : profileFile;
    if (to) await task.run(() => call('profiles.export', { name, to }));
  }
  let ai = $state<Ai | null>(null);
  let key = $state('');
  let skillFolder = $state('');

  task.run(async () => {
    profiles = await call<string[]>('profiles');
    ai = await call<Ai>('ai');
  });

  function adopt(settings: Settings) {
    app.settings = settings;
    draft = $state.snapshot(app.settings) as Settings;
    excluded = draft.exclusions.paths.join('\n');
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    draft.exclusions.paths = excluded.split('\n').map((l) => l.trim()).filter(Boolean);
    await task.run(async () => {
      await saveSettings($state.snapshot(draft) as Settings);
      adopt(app.settings!);
      saved = true;
    });
  }

  async function saveAi() {
    ai = (await task.run(() => call<Ai>('ai.save', { settings: ai!.settings }))) ?? ai;
  }

  function provider() {
    const anthropic = ai!.settings.provider === 'Anthropic';
    ai!.settings.url = anthropic ? 'https://api.anthropic.com' : 'http://localhost:11434/v1';
    ai!.settings.model = anthropic ? 'claude-opus-5-5' : '';
    saveAi();
  }
</script>

<Status {task} />

<form onsubmit={save} oninput={() => (saved = false)}>
  <h2>{t('settings.general')}</h2>
  <div class="row">
    <label class="field">
      {t('settings.language')}
      <select bind:value={draft.language}>
        <option value="En">English</option>
        <option value="Es">Español</option>
      </select>
    </label>
    <label class="field">
      {t('settings.theme')}
      <select bind:value={draft.theme}>
        {#each ['System', 'Light', 'Dark'] as const as theme (theme)}
          <option value={theme}>{t(`theme.${theme}`)}</option>
        {/each}
      </select>
    </label>
  </div>
  <label class="row"><input type="checkbox" bind:checked={draft.notifications} />{t('settings.notifications')}</label>

  <h2>{t('settings.files')}</h2>
  <div class="row">
    <label class="field">
      {t('settings.mode')}
      <select bind:value={draft.mode}>
        {#each ['Move', 'Copy'] as const as mode (mode)}<option value={mode}>{t(`mode.${mode}`)}</option>{/each}
      </select>
    </label>
    <label class="field">
      {t('settings.conflicts')}
      <select bind:value={draft.conflicts}>
        {#each ['Rename', 'Skip', 'Overwrite'] as const as value (value)}
          <option {value}>{t(`conflicts.${value}`)}</option>
        {/each}
      </select>
    </label>
    <label class="field">
      {t('settings.keep')}
      <select bind:value={draft.keep}>
        {#each ['Newest', 'Oldest'] as const as keep (keep)}<option value={keep}>{t(`keep.${keep}`)}</option>{/each}
      </select>
    </label>
  </div>
  <label class="field">{t('settings.exclusions')}<textarea rows="3" bind:value={excluded} spellcheck="false"></textarea></label>
  <div class="row">
    <button class="primary">{t('settings.save')}</button>
    <button type="button" onclick={() => task.run(async () => adopt(await call<Settings>('settings.reset')))}>
      {t('settings.reset')}
    </button>
    {#if saved}<span role="status">{t('settings.saved')}</span>{/if}
  </div>
</form>

<h2>{t('settings.profiles')}</h2>
<div class="row">
  <label class="field">{t('profiles.name')}<input bind:value={profile} /></label>
  <button
    style="align-self: end"
    disabled={!profile}
    onclick={() => task.run(async () => (profiles = await call<string[]>('profiles.save', { name: profile })))}
    >{t('profiles.save')}</button
  >
</div>
<ul class="ledger">
  {#each profiles as name (name)}
    <li style="grid-template-columns: minmax(0, 1fr) auto auto auto">
      <span>{name}</span>
      <button disabled={!isTauri() && !profileFile} onclick={() => exportProfile(name)}>{t('profiles.export')}</button>
      <button onclick={() => task.run(async () => adopt(await call<Settings>('profiles.load', { name })))}>
        {t('profiles.load')}
      </button>
      <button onclick={() => task.run(async () => (profiles = await call<string[]>('profiles.delete', { name })))}>
        {t('profiles.delete')}
      </button>
    </li>
  {/each}
</ul>

<div class="row">
  <label class="field">{t('profiles.file')}<input bind:value={profileFile} spellcheck="false" /></label>
  {#if isTauri()}
    <button style="align-self: end" onclick={async () => (profileFile = (await pickFile()) ?? profileFile)}>
      {t('common.browse')}
    </button>
  {/if}
  <button
    style="align-self: end"
    disabled={!profileFile}
    onclick={() => task.run(async () => (profiles = await call<string[]>('profiles.import', { from: profileFile })))}
    >{t('profiles.import')}</button
  >
</div>

<h2>{t('settings.privacy')}</h2>
<p>{t('settings.privacy.text')}</p>

{#if ai}
  <h2>{t('ai.title')}</h2>
  <label class="row">
    <input type="checkbox" bind:checked={ai.settings.enabled} onchange={saveAi} />{t('ai.enabled')}
  </label>
  <div class="row">
    <label class="field">
      {t('ai.provider')}
      <select bind:value={ai.settings.provider} onchange={provider}>
        <option value="Anthropic">Anthropic</option>
        <option value="OpenAi">{t('ai.openai')}</option>
      </select>
    </label>
    <label class="field">{t('ai.url')}<input bind:value={ai.settings.url} onchange={saveAi} /></label>
    <label class="field">{t('ai.model')}<input bind:value={ai.settings.model} onchange={saveAi} /></label>
    <label class="field">
      {t('ai.max_items')}<input type="number" min="1" bind:value={ai.settings.max_items} onchange={saveAi} />
    </label>
    <label class="field">
      {t('ai.max_tokens')}<input type="number" min="256" bind:value={ai.settings.max_tokens} onchange={saveAi} />
    </label>
  </div>
  <form
    class="row"
    onsubmit={async (e) => {
      e.preventDefault();
      ai = (await task.run(() => call<Ai>('ai.key', { key }))) ?? ai;
      key = '';
    }}
  >
    <label class="field">{t('ai.key')}<input type="password" bind:value={key} autocomplete="off" /></label>
    <button style="align-self: end" disabled={!key}>{t('ai.key.save')}</button>
    {#if ai.hasKey}
      <button
        type="button"
        style="align-self: end"
        onclick={async () => (ai = (await task.run(() => call<Ai>('ai.key', { key: '' }))) ?? ai)}
        >{t('ai.key.remove')}</button
      >
    {/if}
  </form>
  {#if ai.hasKey}<p>{t('ai.key.stored')}</p>{/if}
  {#if ai.keyError}<p class="error">{ai.keyError}</p>{/if}
  <details>
    <summary>{t('ai.base')}</summary>
    <pre>{ai.base}</pre>
  </details>
  <label class="field">
    {t('ai.additions')}<textarea rows="3" bind:value={ai.settings.additions} onchange={saveAi}></textarea>
  </label>
  <div>
    <button
      disabled={!ai.settings.additions}
      onclick={() => {
        ai!.settings.additions = '';
        saveAi();
      }}>{t('ai.additions.reset')}</button
    >
  </div>
  <h2>{t('ai.skills')}</h2>
  <ul class="ledger">
    {#each ai.skills as skill (skill.name)}
      <li style="grid-template-columns: auto minmax(0, 1fr)">
        <input
          type="checkbox"
          id="skill-{skill.name}"
          value={skill.name}
          bind:group={ai.settings.skills}
          onchange={saveAi}
        />
        <div>
          <label for="skill-{skill.name}">{skill.name}</label>
          <div class="soft">{skill.description}</div>
          <details>
            <summary>{t('common.details')}</summary>
            <pre>{skill.body}</pre>
          </details>
        </div>
      </li>
    {/each}
  </ul>
  <div class="row">
    <Folder label="ai.skill.folder" bind:value={skillFolder} />
    <button
      style="align-self: end"
      disabled={!skillFolder}
      onclick={async () => (ai = (await task.run(() => call<Ai>('ai.skill.import', { folder: skillFolder }))) ?? ai)}
      >{t('ai.skill.import')}</button
    >
  </div>
{/if}
