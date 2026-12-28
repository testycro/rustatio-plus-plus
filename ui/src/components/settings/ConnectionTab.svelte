<script>
  import { t } from '$lib/i18n/index.js';
  import Dropdown from '$lib/components/ui/Dropdown.svelte';
  import { PROXY_TYPES } from '$lib/proxy.js';
  import Button from '$lib/components/ui/button.svelte';
  import { Save } from '@lucide/svelte';

  // State from createProxySettings(), kept by the dialog
  let { proxy } = $props();
</script>

<!-- Connection Settings Tab -->
<div class="space-y-3">
  <p class="text-[0.6875rem] text-muted-foreground">
    {t(
      'Route tracker traffic through a proxy instead of a full VPN. Changes apply to new and running instances.'
    )}
  </p>

  <label class="flex cursor-pointer items-center gap-2 text-xs text-foreground">
    <input
      type="checkbox"
      bind:checked={proxy.proxyForm.enabled}
      class="h-3.5 w-3.5 cursor-pointer accent-foreground"
    />
    {t('Use a proxy for tracker traffic')}
  </label>

  <fieldset class="border border-border p-3" disabled={!proxy.proxyForm.enabled}>
    <legend
      class="px-1 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
    >
      {t('Proxy Server')}
    </legend>

    <div class="flex flex-wrap items-center gap-2">
      <label for="proxyType" class="text-[0.6875rem] text-muted-foreground">
        {t('Type')}
      </label>
      <Dropdown
        id="proxyType"
        value={proxy.proxyForm.type}
        onchange={e => proxy.handleProxyTypeChange(e.target.value)}
        class="h-8 w-28 border border-input bg-background px-2 text-xs text-foreground focus:border-ring focus:outline-none"
      >
        {#each PROXY_TYPES as type (type.id)}
          <option value={type.id}>{type.label}</option>
        {/each}
      </Dropdown>

      <label for="proxyHost" class="ml-1 text-[0.6875rem] text-muted-foreground">
        {t('Host')}
      </label>
      <input
        id="proxyHost"
        type="text"
        bind:value={proxy.proxyForm.host}
        placeholder="127.0.0.1"
        class="h-8 min-w-[8rem] flex-1 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none"
      />

      <label for="proxyPort" class="text-[0.6875rem] text-muted-foreground">
        {t('Port')}
      </label>
      <input
        id="proxyPort"
        type="text"
        inputmode="numeric"
        bind:value={proxy.proxyForm.port}
        class="h-8 w-20 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none"
      />
    </div>

    <label
      class="mt-3 flex items-center gap-2 text-xs {proxy.socksLookupAvailable
        ? 'cursor-pointer text-foreground'
        : 'text-muted-foreground'}"
    >
      <input
        type="checkbox"
        bind:checked={proxy.proxyForm.resolveHostnameViaProxy}
        disabled={!proxy.socksLookupAvailable}
        class="h-3.5 w-3.5 accent-foreground"
      />
      {t('Perform hostname lookup via proxy')}
    </label>

    <fieldset class="mt-3 border border-border p-3">
      <legend class="px-1">
        <label
          class="flex cursor-pointer items-center gap-2 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
        >
          <input
            type="checkbox"
            bind:checked={proxy.proxyForm.authentication}
            class="h-3.5 w-3.5 cursor-pointer accent-foreground"
          />
          {t('Authentication')}
        </label>
      </legend>

      <div class="space-y-1.5">
        <div class="flex items-center gap-2">
          <label for="proxyUsername" class="w-20 text-[0.6875rem] text-muted-foreground">
            {t('Username')}
          </label>
          <input
            id="proxyUsername"
            type="text"
            bind:value={proxy.proxyForm.username}
            disabled={!proxy.proxyForm.authentication}
            class="h-8 flex-1 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none disabled:opacity-50"
          />
        </div>
        <div class="flex items-center gap-2">
          <label for="proxyPassword" class="w-20 text-[0.6875rem] text-muted-foreground">
            {t('Password')}
          </label>
          <input
            id="proxyPassword"
            type="password"
            bind:value={proxy.proxyForm.password}
            disabled={!proxy.proxyForm.authentication}
            class="h-8 flex-1 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none disabled:opacity-50"
          />
        </div>
      </div>

      <p class="mt-2 text-[0.625rem] text-muted-foreground">
        {t('Note: the password is saved unencrypted.')}
      </p>
    </fieldset>
  </fieldset>

  <div class="flex items-center gap-2">
    <Button size="sm" onclick={proxy.saveProxySettings} disabled={proxy.proxySaving}>
      <Save size={12} />
      {proxy.proxySaving ? 'Saving...' : t('Save')}
    </Button>
    <Button
      size="sm"
      variant="outline"
      onclick={proxy.testProxySettings}
      disabled={proxy.proxyTesting || !proxy.proxyForm.enabled || !proxy.proxyForm.host}
    >
      {proxy.proxyTesting ? 'Testing...' : t('Test connection')}
    </Button>
  </div>

  {#if proxy.proxyError}
    <p class="text-xs text-stat-leecher">{proxy.proxyError}</p>
  {:else if proxy.proxyMessage}
    <p class="text-xs text-stat-upload">{proxy.proxyMessage}</p>
  {/if}

  <p class="text-xs text-muted-foreground">
    {t(
      'SOCKS5/SOCKS4 with hostname lookup resolve DNS through the proxy (recommended). In Docker, use the host address (e.g. host.docker.internal) instead of localhost.'
    )}
  </p>
</div>
