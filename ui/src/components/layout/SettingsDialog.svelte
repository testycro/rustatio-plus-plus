<script>
  import { t } from '$lib/i18n/index.js';
  import { activeInstanceId, instanceActions } from '$lib/core/instanceStore.js';
  import { get } from 'svelte/store';
  import { getRunMode } from '$lib/api.js';
  import BaseModal from '../common/BaseModal.svelte';
  import { presetInstanceSettings } from '$lib/presets/customPreset.js';
  import { Settings, X } from '@lucide/svelte';
  import ClientsManager from '../config/ClientsManager.svelte';
  import { quickClicks } from '$lib/core/quickClicks.js';
  import { createProxySettings } from '$lib/settings/proxySettings.svelte.js';
  import { createPresetManager } from '$lib/settings/presetManager.svelte.js';
  import GeneralTab from '../settings/GeneralTab.svelte';
  import ConnectionTab from '../settings/ConnectionTab.svelte';
  import PresetsTab from '../settings/PresetsTab.svelte';
  import PresetDialogs from '../settings/PresetDialogs.svelte';
  import TipsTab from '../settings/TipsTab.svelte';

  let { isOpen = $bindable(false) } = $props();

  // Tab state
  let activeTab = $state('general');

  // The peer sharing options are hidden until ten quick clicks on the level of the VPN tip, and
  // again after ten others
  const PEER_SHARING_KEY = 'rustatio-peer-sharing-unlocked';
  let peerSharingUnlocked = $state(localStorage.getItem(PEER_SHARING_KEY) === 'true');
  const countSecretClick = quickClicks(10, () => {
    if (getRunMode() === 'wasm') return;
    peerSharingUnlocked = !peerSharingUnlocked;
    if (peerSharingUnlocked) localStorage.setItem(PEER_SHARING_KEY, 'true');
    else localStorage.removeItem(PEER_SHARING_KEY);
    if (peerSharingUnlocked) activeTab = 'general';
  });

  // Client management: state file on server/desktop, localStorage in the browser build
  const clientsSupported = true;

  // Proxy settings (server and desktop only)
  const proxySupported = getRunMode() !== 'wasm';
  const proxy = createProxySettings();

  $effect(() => {
    if (isOpen) {
      proxy.loadProxySettings();
    }
  });

  const presets = createPresetManager();

  $effect(() => {
    if (isOpen) {
      presets.loadPresetState();
    }
  });

  function close() {
    isOpen = false;
  }

  function applyPreset(preset) {
    const active = get(activeInstanceId);
    if (active !== null) {
      instanceActions.updateInstance(active, presetInstanceSettings(preset.settings));
    }
    close();
  }
</script>

{#if isOpen}
  <BaseModal
    bind:open={isOpen}
    onClose={close}
    titleId="settings-title"
    maxWidthClass="max-w-2xl"
    panelClass="max-h-[85vh] flex flex-col"
  >
    <!-- Header -->
    <div class="flex flex-shrink-0 items-center justify-between border-b border-border px-3 py-2">
      <div class="flex items-center gap-2">
        <span class="flex h-6 w-6 items-center justify-center border border-border bg-muted">
          <Settings size={12} class="text-muted-foreground" />
        </span>
        <div>
          <h2
            id="settings-title"
            class="text-xs font-semibold uppercase tracking-wider text-foreground"
          >
            {t('Settings')}
          </h2>
          <p class="text-[0.625rem] text-muted-foreground">{t('Presets and configuration')}</p>
        </div>
      </div>
      <button
        onclick={close}
        class="flex h-6 w-6 cursor-pointer items-center justify-center text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
        aria-label={t('Close dialog')}
      >
        <X size={14} />
      </button>
    </div>

    <!-- Tabs -->
    <div class="flex flex-shrink-0 border-b border-border">
      <button
        class="flex-1 cursor-pointer px-3 py-1.5 text-[0.6875rem] font-medium transition-colors {activeTab ===
        'general'
          ? 'border-b-2 border-primary bg-primary/5 text-primary'
          : 'text-muted-foreground hover:text-foreground'}"
        onclick={() => (activeTab = 'general')}
      >
        {t('General')}
      </button>
      {#if proxySupported}
        <button
          class="flex-1 cursor-pointer px-3 py-1.5 text-[0.6875rem] font-medium transition-colors {activeTab ===
          'connection'
            ? 'border-b-2 border-primary bg-primary/5 text-primary'
            : 'text-muted-foreground hover:text-foreground'}"
          onclick={() => (activeTab = 'connection')}
        >
          {t('Connection')}
        </button>
      {/if}
      {#if clientsSupported}
        <button
          class="flex-1 cursor-pointer px-3 py-1.5 text-[0.6875rem] font-medium transition-colors {activeTab ===
          'clients'
            ? 'border-b-2 border-primary bg-primary/5 text-primary'
            : 'text-muted-foreground hover:text-foreground'}"
          onclick={() => (activeTab = 'clients')}
        >
          {t('Clients')}
        </button>
      {/if}
      <button
        class="flex-1 cursor-pointer px-3 py-1.5 text-[0.6875rem] font-medium transition-colors {activeTab ===
        'presets'
          ? 'border-b-2 border-primary bg-primary/5 text-primary'
          : 'text-muted-foreground hover:text-foreground'}"
        onclick={() => (activeTab = 'presets')}
      >
        {t('Presets')}
      </button>
      <button
        class="flex-1 cursor-pointer px-3 py-1.5 text-[0.6875rem] font-medium transition-colors {activeTab ===
        'tips'
          ? 'border-b-2 border-primary bg-primary/5 text-primary'
          : 'text-muted-foreground hover:text-foreground'}"
        onclick={() => (activeTab = 'tips')}
      >
        {t('Detection tips')}
      </button>
    </div>

    <!-- Content -->
    <div class="flex-1 overflow-y-auto p-3">
      {#if activeTab === 'general'}
        <GeneralTab {peerSharingUnlocked} />
      {:else if activeTab === 'connection'}
        <ConnectionTab {proxy} />
      {:else if activeTab === 'clients'}
        <!-- Clients Tab -->
        <ClientsManager />
      {:else if activeTab === 'presets'}
        <PresetsTab {presets} {applyPreset} />
      {:else if activeTab === 'tips'}
        <TipsTab onSecretClick={countSecretClick} />
      {/if}
    </div>
  </BaseModal>
{/if}

<PresetDialogs {presets} />
