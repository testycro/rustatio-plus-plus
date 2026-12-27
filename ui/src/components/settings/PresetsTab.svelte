<script>
  import { t } from '$lib/i18n/index.js';
  import Button from '$lib/components/ui/button.svelte';
  import { builtInPresets } from '$lib/presets/index.js';
  import { Check, Copy, Download, Pencil, Save, Trash2, Upload } from '@lucide/svelte';
  import PresetIcon from '../config/PresetIcon.svelte';
  import PresetSummary from '../config/PresetSummary.svelte';

  // presets: state from createPresetManager(), kept by the dialog
  let { presets, applyPreset } = $props();

  let fileInput = $state(null);

  function triggerImport() {
    fileInput?.click();
  }
</script>

<!-- Presets Tab -->
<div class="space-y-6">
  <!-- Info box about Apply vs Default -->
  <div class="border border-border bg-background p-3">
    <p class="text-[0.6875rem] text-muted-foreground">
      <span class="font-semibold text-foreground">{t('Apply')}</span>
      {t('applies a preset to the current instance only.')}
      <span class="font-semibold text-foreground">{t('Set Default')}</span>
      {t("makes new instances/torrents use this preset's settings automatically.")}
    </p>
    <p class="text-xs text-muted-foreground mt-2">
      {t('Default used for watch-folder imports:')}
      <span class="text-foreground font-medium">{presets.defaultPresetName}</span>
    </p>
  </div>

  <!-- Built-in Presets -->
  <div>
    <h3
      class="mb-2 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
    >
      {t('Built-in Presets')}
    </h3>
    <div class="space-y-3">
      {#each builtInPresets as preset (preset.id)}
        <div
          class="border border-border p-3 transition-colors hover:border-primary/40 {preset.recommended
            ? 'ring-1 ring-primary/30'
            : ''}"
        >
          <!-- Header row with title and action button -->
          <div class="flex items-start justify-between gap-3 mb-2">
            <div class="flex items-center gap-2 flex-wrap flex-1 min-w-0">
              <PresetIcon icon={preset.icon} size={20} class="flex-shrink-0 text-primary" />
              <h3 class="font-semibold text-foreground">{preset.name}</h3>
              {#if preset.recommended}
                <span
                  class="border border-primary/40 bg-primary/10 px-1.5 py-px text-[0.5625rem] font-semibold uppercase tracking-wider text-primary"
                >
                  {t('Recommended')}
                </span>
              {/if}
            </div>
            <!-- Action buttons in header -->
            <div class="flex items-center gap-1 flex-shrink-0">
              {#if presets.appliedPresetId === preset.id}
                <span
                  class="inline-flex items-center gap-1 border border-stat-upload/40 bg-stat-upload/10 px-1.5 py-0.5 text-[0.625rem] font-semibold text-stat-upload"
                >
                  <Check size={14} strokeWidth={2.5} />
                  {t('Applied')}
                </span>
              {:else}
                <Button size="sm" onclick={() => applyPreset(preset)}>{t('Apply')}</Button>
              {/if}
              {#if presets.defaultPresetId === preset.id}
                <button
                  onclick={() => presets.clearDefault()}
                  class="ml-1 cursor-pointer border border-primary/40 bg-primary/10 px-1.5 py-0.5 text-[0.625rem] font-medium text-primary transition-colors hover:bg-primary/20"
                  title={t('Click to clear default')}
                >
                  {t('★ Default')}
                </button>
              {:else}
                <button
                  onclick={() => presets.setAsDefault(preset)}
                  class="ml-1 cursor-pointer border border-border px-1.5 py-0.5 text-[0.625rem] font-medium transition-colors hover:bg-muted"
                  title={t('Set as default for new instances')}
                >
                  {t('Set Default')}
                </button>
              {/if}
              <button
                onclick={() => presets.duplicatePreset(preset)}
                class="p-2 rounded text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                aria-label={t('Duplicate preset')}
                title={t('Duplicate as a custom preset')}
              >
                <Copy size={16} />
              </button>
            </div>
          </div>

          <p class="mb-2 text-[0.6875rem] text-muted-foreground">{preset.description}</p>

          <PresetSummary settings={preset.settings} definitions={presets.summaryDefinitions} />

          <!-- Tips -->
          <details class="text-xs">
            <summary
              class="cursor-pointer text-muted-foreground hover:text-foreground transition-colors"
            >
              {t('Why these settings?')}
            </summary>
            <ul class="mt-2 space-y-1 text-muted-foreground pl-4">
              {#each preset.tips as tip, tipIndex (tipIndex)}
                <li class="list-disc">{tip}</li>
              {/each}
            </ul>
          </details>
        </div>
      {/each}
    </div>
  </div>

  <!-- Custom Presets -->
  <div>
    <h3
      class="mb-2 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
    >
      {t('Custom Presets')}
    </h3>

    {#if presets.customPresets.length > 0}
      <div class="space-y-3 mb-4">
        {#each presets.customPresets as preset (preset.id)}
          <div class="border border-border p-3 transition-colors hover:border-primary/40">
            <!-- Header row with title and action buttons -->
            <div class="flex items-start justify-between gap-3 mb-2">
              <div class="flex items-center gap-2 flex-wrap flex-1 min-w-0">
                <PresetIcon icon={preset.icon} size={20} class="flex-shrink-0 text-primary" />
                <h3 class="font-semibold text-foreground">{preset.name}</h3>
                <span
                  class="border border-border bg-muted px-1.5 py-px text-[0.5625rem] uppercase tracking-wider text-muted-foreground"
                >
                  {t('Custom')}
                </span>
              </div>
              <!-- Action buttons in header -->
              <div class="flex items-center gap-1 flex-shrink-0">
                {#if presets.appliedPresetId === preset.id}
                  <span
                    class="inline-flex items-center gap-1 border border-stat-upload/40 bg-stat-upload/10 px-1.5 py-0.5 text-[0.625rem] font-semibold text-stat-upload"
                  >
                    <Check size={14} strokeWidth={2.5} />
                    {t('Applied')}
                  </span>
                {:else}
                  <Button size="sm" onclick={() => applyPreset(preset)}>
                    {t('Apply')}
                  </Button>
                {/if}
                {#if presets.defaultPresetId === preset.id}
                  <button
                    onclick={() => presets.clearDefault()}
                    class="cursor-pointer border border-primary/40 bg-primary/10 px-1.5 py-0.5 text-[0.625rem] font-medium text-primary transition-colors hover:bg-primary/20"
                    title={t('Click to clear default')}
                  >
                    {t('★ Default')}
                  </button>
                {:else}
                  <button
                    onclick={() => presets.setAsDefault(preset)}
                    class="cursor-pointer border border-border px-1.5 py-0.5 text-[0.625rem] font-medium transition-colors hover:bg-muted"
                    title={t('Set as default for new instances')}
                  >
                    {t('Set Default')}
                  </button>
                {/if}
                <button
                  onclick={() => presets.duplicatePreset(preset)}
                  class="p-2 rounded text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                  aria-label={t('Duplicate preset')}
                  title={t('Duplicate preset')}
                >
                  <Copy size={16} />
                </button>
                <button
                  onclick={() => presets.openEditPreset(preset)}
                  class="p-2 rounded text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                  aria-label={t('Edit preset')}
                  title={t('Edit preset')}
                >
                  <Pencil size={16} />
                </button>
                <button
                  onclick={() => presets.deleteCustomPreset(preset.id)}
                  class="p-2 rounded hover:bg-stat-leecher/10 text-muted-foreground hover:text-stat-leecher transition-colors"
                  aria-label={t('Delete preset')}
                >
                  <Trash2 size={16} />
                </button>
              </div>
            </div>

            <p class="mb-2 text-[0.6875rem] text-muted-foreground">{preset.description}</p>

            <PresetSummary settings={preset.settings} definitions={presets.summaryDefinitions} />
          </div>
        {/each}
      </div>
    {:else}
      <p class="mb-2.5 text-[0.6875rem] text-muted-foreground">
        {t('No custom presets yet. Save the current instance as a preset or import a preset file.')}
      </p>
    {/if}

    <!-- Import/Export Section -->
    <div class="space-y-3 border border-dashed border-border p-3">
      <!-- Save current config -->
      <div>
        <h4 class="font-medium text-foreground mb-2">{t('Save Current as Preset')}</h4>
        <p class="mb-2 text-[0.6875rem] text-muted-foreground">
          {t('Save the active instance configuration directly into your custom presets.')}
        </p>
        <button
          type="button"
          onclick={presets.openSaveDialog}
          class="cursor-pointer bg-primary px-2.5 py-1 text-[0.6875rem] font-medium text-primary-foreground transition-colors hover:bg-primary/90"
        >
          <Save size={16} />
          {t('Save Preset')}
        </button>
        {#if presets.exportSuccess}
          <p class="text-[0.6875rem] text-stat-upload">{presets.exportSuccess}</p>
        {/if}
      </div>

      <!-- Export current config -->
      <div class="border-t border-border pt-4">
        <h4 class="font-medium text-foreground mb-2">{t('Export Current Config')}</h4>
        <p class="mb-2 text-[0.6875rem] text-muted-foreground">
          {t('Save your current configuration as a JSON file that can be shared and imported.')}
        </p>
        <button
          type="button"
          onclick={presets.openExportDialog}
          class="cursor-pointer bg-primary px-2.5 py-1 text-[0.6875rem] font-medium text-primary-foreground transition-colors hover:bg-primary/90"
        >
          <Download size={16} />
          {t('Export Config')}
        </button>
      </div>

      <!-- Import preset -->
      <div class="border-t border-border pt-4">
        <h4 class="font-medium text-foreground mb-2">{t('Import Preset File')}</h4>
        <input
          bind:this={fileInput}
          type="file"
          accept=".json"
          class="hidden"
          onchange={presets.handleFileImport}
        />
        <button
          type="button"
          onclick={triggerImport}
          class="cursor-pointer border border-border px-2.5 py-1 text-[0.6875rem] font-medium transition-colors hover:bg-muted"
        >
          <Upload size={16} />
          {t('Import Preset')}
        </button>
        {#if presets.importError}
          <p class="text-[0.6875rem] text-stat-leecher">{presets.importError}</p>
        {/if}
        {#if presets.importSuccess}
          <p class="text-[0.6875rem] text-stat-upload">{presets.importSuccess}</p>
        {/if}
      </div>
    </div>
  </div>
</div>
