<script>
  import { t } from '$lib/i18n/index.js';
  import { onMount } from 'svelte';
  import { isDaemonRunning } from '$lib/daemon/daemonApi.js';
  import { viewMode } from '$lib/grid/gridStore.js';
  import { cn } from '$lib/core/utils.js';
  import { TriangleAlert } from '@lucide/svelte';

  // Shown above the stop conditions while the daemon runs: its rules can replace them.
  // `linked`: a button opens the check of the Statistics page (not from a dialog: the
  // settings being edited would be lost).
  let { linked = false, class: className = '' } = $props();

  let running = $state(false);

  onMount(async () => {
    running = await isDaemonRunning();
  });
</script>

{#if running}
  <div
    role="status"
    class={cn(
      'flex items-start gap-1.5 rounded-md border border-amber-500/40 bg-amber-500/10 p-2 text-xs text-foreground',
      className
    )}
  >
    <TriangleAlert size={14} class="mt-0.5 flex-shrink-0 text-amber-500" />
    <div class="space-y-0.5">
      <p>
        {t(
          'The daemon is running: its rules can replace some or all of these stop conditions. Watch out for conflicts.'
        )}
      </p>
      {#if linked}
        <button
          type="button"
          class="cursor-pointer underline underline-offset-2 hover:text-primary"
          onclick={() => viewMode.set('stats')}
        >
          {t('Check the conflicts in Statistics')}
        </button>
      {:else}
        <p class="text-muted-foreground">
          {t('The Statistics page lists the conflicts with your torrents.')}
        </p>
      {/if}
    </div>
  </div>
{/if}
