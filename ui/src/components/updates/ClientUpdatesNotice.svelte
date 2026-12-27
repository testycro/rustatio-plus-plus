<script>
  // New versions of the emulated clients, from the latest client catalog of the project. Asked at
  // launch and every 12 hours; nothing changes until the user accepts. Instances keep their
  // version: only the versions offered for each client change.
  import { onMount } from 'svelte';
  import { X } from '@lucide/svelte';
  import { t } from '$lib/i18n/index.js';
  import { api } from '$lib/api.js';
  import Button from '$lib/components/ui/button.svelte';
  import { devLog } from '$lib/core/devLog.js';
  import { startUpdateSchedule } from '$lib/core/updateSchedule.js';

  let { onApplied = async () => {} } = $props();

  const SHOWN_CLIENTS = 5;

  let updates = $state([]);
  let visible = $state(false);
  let applying = $state(false);
  let error = $state('');

  let versionCount = $derived(updates.reduce((count, update) => count + update.versions.length, 0));

  async function check() {
    if (applying) return;
    const result = await api.checkClientUpdates();
    if (result?.catalog_error) devLog('warn', 'Client catalog not read:', result.catalog_error);
    const found = Array.isArray(result?.updates) ? result.updates : [];
    if (applying) return;
    updates = found;
    error = '';
    visible = found.length > 0;
  }

  async function apply() {
    applying = true;
    error = '';
    try {
      await api.applyClientUpdates($state.snapshot(updates));
      visible = false;
      updates = [];
      await onApplied();
    } catch (e) {
      console.error('Failed to update the clients:', e);
      error = t('Failed to update the clients: {e}', { e: e?.message ?? e });
    } finally {
      applying = false;
    }
  }

  // Asked again at the next launch or after 12 hours
  function later() {
    visible = false;
  }

  onMount(() => startUpdateSchedule(check));
</script>

{#if visible}
  <div
    class="pointer-events-auto w-full border border-border bg-card p-3"
    role="alertdialog"
    aria-labelledby="client-updates-title"
  >
    <div class="flex flex-col gap-3">
      <div class="flex items-start justify-between gap-2">
        <div class="min-w-0">
          <h3 id="client-updates-title" class="font-semibold text-foreground">
            {t('Client updates available')}
          </h3>
          <p class="mt-1 text-sm text-muted-foreground">
            {versionCount === 1
              ? t('1 new client version')
              : t('{count} new client versions', { count: versionCount })}
          </p>
        </div>
        <button
          onclick={later}
          class="text-muted-foreground hover:text-foreground"
          aria-label={t('Dismiss')}
        >
          <X size={20} />
        </button>
      </div>

      <ul class="flex flex-col gap-1 text-xs text-foreground">
        {#each updates.slice(0, SHOWN_CLIENTS) as update (update.id)}
          <li class="flex gap-2">
            <span class="shrink-0 font-medium">{update.name}</span>
            <span class="truncate text-muted-foreground" title={update.versions.join(', ')}>
              {update.versions.join(', ')}
            </span>
          </li>
        {/each}
        {#if updates.length > SHOWN_CLIENTS}
          <li class="text-muted-foreground">
            {t('and {count} more clients', { count: updates.length - SHOWN_CLIENTS })}
          </li>
        {/if}
      </ul>

      <p class="text-xs text-muted-foreground">
        {t('Instances keep their current client version.')}
      </p>

      {#if error}
        <p class="text-sm text-destructive">{error}</p>
      {/if}

      <div class="flex gap-2">
        <Button onclick={apply} disabled={applying} class="flex-1">
          {applying ? t('Updating...') : t('Update clients')}
        </Button>
        <Button onclick={later} variant="outline" disabled={applying}>{t('Later')}</Button>
      </div>
    </div>
  </div>
{/if}
