<script>
  // Update modes of the desktop app and of the server behind the UI.
  import { onMount } from 'svelte';
  import { t } from '$lib/i18n/index.js';
  import { getRunMode, getServerUpdate, setServerUpdateMode } from '$lib/api.js';
  import UpdateModeOptions from '../updates/UpdateModeOptions.svelte';
  import { effectiveMode } from '$lib/core/updateModes.js';
  import {
    desktopUpdates,
    desktopUpdateModes,
    isDesktop,
    isPortable,
    setDesktopUpdateMode,
  } from '$lib/core/desktopUpdateMode.svelte.js';
  import { announceServerUpdateStatus } from '$lib/core/serverUpdateEvents.js';

  const serverMode = getRunMode() === 'server';
  const desktopMode = $derived(effectiveMode(desktopUpdates.mode, desktopUpdateModes));

  let serverStatus = $state(null);
  let saving = $state(false);
  let error = $state('');

  async function chooseServerMode(mode) {
    saving = true;
    error = '';
    try {
      serverStatus = await setServerUpdateMode(mode);
      announceServerUpdateStatus(serverStatus);
    } catch (e) {
      error = t('Could not save the choice: {e}', { e: e?.message ?? e });
    } finally {
      saving = false;
    }
  }

  onMount(() => {
    if (!serverMode) return;
    getServerUpdate()
      .then(status => {
        serverStatus = status;
      })
      .catch(e => console.error('Failed to read the server update settings:', e));
  });
</script>

{#if isDesktop || serverStatus}
  <div class="border border-border p-3">
    <h3
      class="mb-1.5 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
    >
      {t('App updates')}
    </h3>
    <p class="mb-2.5 text-[0.6875rem] text-muted-foreground">
      {t('New versions are looked for at launch, then every 12 hours.')}
    </p>

    {#if isDesktop}
      <div class="flex flex-col gap-2">
        {#if serverStatus}
          <h4 class="text-xs font-semibold text-foreground">{t('This app')}</h4>
        {/if}
        <UpdateModeOptions
          modes={desktopUpdateModes}
          value={desktopMode}
          target="app"
          name="desktop-update-mode"
          onChange={setDesktopUpdateMode}
        />
        {#if isPortable}
          <p class="text-xs text-muted-foreground">
            {t('The portable edition is updated by hand: extract the new ZIP over this folder.')}
          </p>
        {/if}
      </div>
    {/if}

    {#if serverStatus}
      <div class="flex flex-col gap-2" class:mt-4={isDesktop}>
        {#if isDesktop}
          <h4 class="text-xs font-semibold text-foreground">{t('The server')}</h4>
        {/if}
        <UpdateModeOptions
          modes={serverStatus.modes}
          value={serverStatus.mode}
          target="server"
          name="server-update-mode"
          disabled={saving}
          onChange={chooseServerMode}
        />
        <p class="text-xs text-muted-foreground">
          {#if serverStatus.deployment === 'docker'}
            {t('This server runs in Docker: update it by pulling the new image.')}
          {:else if !serverStatus.self_update}
            {t(
              'This server cannot replace its binary (build from the sources, or folder not writable): update it by hand.'
            )}
          {:else}
            {t('This setting applies to everyone using this server.')}
          {/if}
        </p>
        {#if error}
          <p class="text-xs text-destructive">{error}</p>
        {/if}
      </div>
    {/if}
  </div>
{/if}
