<script>
  import { t } from '$lib/i18n/index.js';
  import { TriangleAlert } from '@lucide/svelte';

  // Torrents known by their tracker that would get another client (see `countClientChanges`)
  let { running = 0, paused = 0 } = $props();
</script>

{#if running + paused > 0}
  <div
    role="status"
    class="flex items-start gap-1.5 rounded-md border border-amber-500/40 bg-amber-500/10 p-2 text-xs text-foreground"
  >
    <TriangleAlert size={14} class="mt-0.5 flex-shrink-0 text-amber-500" />
    <div class="space-y-0.5">
      {#if running > 0}
        <p>
          {t(
            '{count} running torrent(s) will change client: the tracker sees the old client stop, then the new one start.',
            { count: running }
          )}
        </p>
      {/if}
      {#if paused > 0}
        <p>
          {t(
            '{count} paused torrent(s) will change client: the tracker sees the old client stop now, and the new one start on resume.',
            { count: paused }
          )}
        </p>
      {/if}
    </div>
  </div>
{/if}
