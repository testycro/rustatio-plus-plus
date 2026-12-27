<script>
  // First-launch question: how the desktop app, then the server behind the UI, should update.
  // Asked once, only where installing is possible; the settings change it later.
  import { onMount } from 'svelte';
  import { t } from '$lib/i18n/index.js';
  import BaseModal from '../common/BaseModal.svelte';
  import Button from '$lib/components/ui/button.svelte';
  import UpdateModeOptions from './UpdateModeOptions.svelte';
  import { getServerUpdate, setServerUpdateMode } from '$lib/api.js';
  import { needsModeChoice } from '$lib/core/updateModes.js';
  import {
    desktopUpdates,
    desktopUpdateModes,
    isDesktop,
    setDesktopUpdateMode,
  } from '$lib/core/desktopUpdateMode.svelte.js';
  import { announceServerUpdateStatus } from '$lib/core/serverUpdateEvents.js';

  let { serverMode = false } = $props();

  let serverStatus = $state(null);
  let choice = $state('ask');
  let saving = $state(false);
  let error = $state('');
  // "Later": asked again at the next launch
  let postponed = $state(false);

  const askDesktop = $derived(
    isDesktop && needsModeChoice(desktopUpdates.mode, desktopUpdateModes)
  );
  const askServer = $derived(
    !askDesktop &&
      serverStatus !== null &&
      !serverStatus.mode_chosen &&
      serverStatus.modes?.includes('auto')
  );
  const target = $derived(askDesktop ? 'app' : 'server');
  const open = $derived(!postponed && (askDesktop || askServer));

  async function confirm() {
    error = '';
    if (askDesktop) {
      setDesktopUpdateMode(choice);
      choice = 'ask';
      return;
    }
    saving = true;
    try {
      serverStatus = await setServerUpdateMode(choice);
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

<BaseModal
  {open}
  closeOnBackdrop={false}
  closeOnEscape={false}
  zIndexClass="z-[85]"
  maxWidthClass="max-w-lg"
  titleId="update-mode-title"
>
  <div class="flex flex-col gap-4 p-5">
    <div>
      <h2 id="update-mode-title" class="text-lg font-semibold text-foreground">
        {target === 'server' ? t('Server updates') : t('Updates of Rustatio++')}
      </h2>
      <p class="mt-1 text-sm text-muted-foreground">
        {target === 'server'
          ? t(
              'How should this server install new versions? Instances that were running start again after a restart.'
            )
          : t('How should Rustatio++ install new versions?')}
      </p>
    </div>

    <UpdateModeOptions
      modes={target === 'server' ? serverStatus?.modes : desktopUpdateModes}
      value={choice}
      {target}
      name="first-update-mode"
      disabled={saving}
      onChange={mode => (choice = mode)}
    />

    <p class="text-xs text-muted-foreground">
      {t('You can change this at any time in Settings, General tab.')}
    </p>

    {#if error}
      <p class="text-sm text-destructive">{error}</p>
    {/if}

    <div class="flex justify-end gap-2">
      <Button onclick={() => (postponed = true)} variant="outline" disabled={saving}>
        {t('Later')}
      </Button>
      <Button onclick={confirm} disabled={saving}>{t('Save')}</Button>
    </div>
  </div>
</BaseModal>
