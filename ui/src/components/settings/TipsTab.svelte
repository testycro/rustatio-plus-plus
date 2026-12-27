<script>
  import { t } from '$lib/i18n/index.js';
  import ImportanceBadge from '../common/ImportanceBadge.svelte';
  import { DETECTION_TIPS } from '$lib/stats/detectionTips.js';

  // Clicks on the level of the VPN tip (unlock the peer sharing options)
  let { onSecretClick } = $props();
</script>

<!-- Detection Tips Tab -->
<div class="space-y-4">
  <p class="mb-2.5 text-[0.6875rem] text-muted-foreground">
    {t('Follow these guidelines to minimize the risk of detection by private trackers.')}
  </p>

  {#each DETECTION_TIPS as tip (tip.id)}
    <div class="border border-border p-3">
      <div class="flex flex-col gap-2">
        <div class="flex items-center justify-between gap-3">
          <h3 class="font-semibold text-foreground">{tip.title}</h3>
          {#if tip.id === 'vpn'}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
            <span class="select-none" onclick={onSecretClick}>
              <ImportanceBadge importance={tip.importance} class="px-2 py-1 text-xs" />
            </span>
          {:else}
            <ImportanceBadge importance={tip.importance} class="px-2 py-1 text-xs" />
          {/if}
        </div>
        <p class="text-[0.6875rem] text-muted-foreground">{tip.description}</p>
      </div>
    </div>
  {/each}
</div>
