<script>
  // What happens to the torrent files of watch folder instances deleted from the grid: kept
  // (they are loaded again at the next start), archived, or deleted.
  import { t } from '$lib/i18n/index.js';
  import ArchiveOption from '../common/ArchiveOption.svelte';
  import { archiveSupported, deleteWatchFiles } from '$lib/core/archiveDir.js';

  let { idPrefix = 'grid-delete' } = $props();
  const supported = archiveSupported();
</script>

{#if supported}
  <ArchiveOption idPrefix="{idPrefix}-archive" disabled={$deleteWatchFiles} />
  <label class="mt-2 flex cursor-pointer items-start gap-2">
    <input
      id="{idPrefix}-files"
      type="checkbox"
      bind:checked={$deleteWatchFiles}
      class="mt-0.5 h-3.5 w-3.5 cursor-pointer rounded-none border-input accent-primary"
    />
    <span class="flex flex-col">
      <span class="text-xs text-foreground">
        {t('Also delete the .torrent file from the watch folder')}
      </span>
      <span class="text-[0.6875rem] leading-4 text-muted-foreground">
        {t('It is not loaded again. Only torrents loaded from the watch folder have one.')}
      </span>
    </span>
  </label>
{/if}
