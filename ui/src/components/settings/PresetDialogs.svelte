<script>
  import { t } from '$lib/i18n/index.js';
  import { describePresetClientProblem } from '$lib/presets/presetClientCheck.js';
  import { X } from '@lucide/svelte';
  import BaseModal from '../common/BaseModal.svelte';
  import ConfirmDialog from '../common/ConfirmDialog.svelte';
  import PresetEditorDialog from '../config/PresetEditorDialog.svelte';

  // Dialogs of the Presets tab, outside the settings dialog so that they are not nested in it.
  // presets: state from createPresetManager(), kept by the settings dialog
  let { presets } = $props();
</script>

<!-- Save Preset Dialog -->
{#if presets.showSaveDialog}
  <BaseModal
    bind:open={presets.showSaveDialog}
    onClose={() => (presets.showSaveDialog = false)}
    titleId="save-dialog-title"
    maxWidthClass="max-w-md"
    panelClass="max-h-[85vh] flex flex-col"
  >
    <div class="flex items-center justify-between p-4 border-b border-border">
      <h3
        id="save-dialog-title"
        class="text-xs font-semibold uppercase tracking-wider text-foreground"
      >
        {t('Save preset')}
      </h3>
      <button
        onclick={() => (presets.showSaveDialog = false)}
        class="p-1 flex h-6 w-6 items-center justify-center text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
        aria-label={t('Close dialog')}
      >
        <X size={18} />
      </button>
    </div>

    <div class="p-4 space-y-4">
      <div>
        <label
          for="save-preset-name"
          class="mb-1 block text-[0.625rem] uppercase tracking-wider text-muted-foreground"
        >
          {t('Preset Name')} <span class="text-stat-leecher">*</span>
        </label>
        <input
          id="save-preset-name"
          type="text"
          bind:value={presets.exportPresetName}
          placeholder={t('e.g., My Tracker Config')}
          class="w-full h-8 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none"
        />
      </div>

      <div>
        <label
          for="save-preset-description"
          class="mb-1 block text-[0.625rem] uppercase tracking-wider text-muted-foreground"
        >
          {t('Description')} <span class="text-muted-foreground text-xs">{t('(optional)')}</span>
        </label>
        <textarea
          id="save-preset-description"
          bind:value={presets.exportPresetDescription}
          placeholder={t('Describe what this preset is for...')}
          rows="2"
          class="w-full h-8 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none resize-none"
        ></textarea>
      </div>

      <label class="flex cursor-pointer items-start gap-2 text-xs text-foreground">
        <input
          type="checkbox"
          class="mt-0.5 h-3.5 w-3.5 accent-foreground"
          bind:checked={presets.exportUseLatestVersion}
        />
        <span>
          {t('Always use the latest version of the client')}
          <span class="block text-[0.6875rem] text-muted-foreground">
            {t('Newest saved version when applied, or the default client if this one was deleted.')}
          </span>
        </span>
      </label>

      {#if presets.exportError}
        <p class="text-sm text-stat-leecher">{presets.exportError}</p>
      {/if}
    </div>

    <div class="flex justify-end gap-3 p-4 border-t border-border">
      <button
        type="button"
        onclick={() => (presets.showSaveDialog = false)}
        class="cursor-pointer border border-border px-2.5 py-1 text-[0.6875rem] font-medium transition-colors hover:bg-muted"
      >
        {t('Cancel')}
      </button>
      <button
        type="button"
        onclick={() => presets.savePreset(false)}
        class="cursor-pointer border border-border px-2.5 py-1 text-[0.6875rem] font-medium transition-colors hover:bg-muted"
      >
        {t('Save')}
      </button>
      <button
        type="button"
        onclick={() => presets.savePreset(true)}
        class="cursor-pointer bg-primary px-2.5 py-1 text-[0.6875rem] font-semibold text-primary-foreground transition-colors hover:bg-primary/90"
      >
        {t('Save and Set Default')}
      </button>
    </div>
  </BaseModal>
{/if}

<ConfirmDialog
  bind:open={presets.clientFallbackOpen}
  title={t('Client not available')}
  message={presets.clientFallbackProblem
    ? describePresetClientProblem(presets.clientFallbackProblem)
    : ''}
  kind="warning"
  cancelLabel={t('Cancel import')}
  confirmLabel={presets.clientFallbackProblem?.kind === 'missing-version'
    ? t('Use latest version')
    : t('Use default client')}
  onCancel={() => presets.answerClientFallback(false)}
  onConfirm={() => presets.answerClientFallback(true)}
/>

<PresetEditorDialog
  bind:open={presets.showEditDialog}
  preset={presets.editingPreset}
  definitions={presets.editorDefinitions}
  onSave={presets.saveEditedPreset}
/>

<!-- Export Preset Dialog -->
{#if presets.showExportDialog}
  <BaseModal
    bind:open={presets.showExportDialog}
    onClose={() => (presets.showExportDialog = false)}
    titleId="export-dialog-title"
    maxWidthClass="max-w-md"
    panelClass="max-h-[85vh] flex flex-col"
  >
    <!-- Header -->
    <div class="flex items-center justify-between p-4 border-b border-border">
      <h3
        id="export-dialog-title"
        class="text-xs font-semibold uppercase tracking-wider text-foreground"
      >
        {t('Export preset')}
      </h3>
      <button
        onclick={() => (presets.showExportDialog = false)}
        class="p-1 flex h-6 w-6 items-center justify-center text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
        aria-label={t('Close dialog')}
      >
        <X size={18} />
      </button>
    </div>

    <!-- Content -->
    <div class="p-4 space-y-4">
      <div>
        <label
          for="preset-name"
          class="mb-1 block text-[0.625rem] uppercase tracking-wider text-muted-foreground"
        >
          {t('Preset Name')} <span class="text-stat-leecher">*</span>
        </label>
        <input
          id="preset-name"
          type="text"
          bind:value={presets.exportPresetName}
          placeholder={t('e.g., My Tracker Config')}
          class="w-full h-8 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none"
        />
      </div>

      <div>
        <label
          for="preset-description"
          class="mb-1 block text-[0.625rem] uppercase tracking-wider text-muted-foreground"
        >
          {t('Description')} <span class="text-muted-foreground text-xs">{t('(optional)')}</span>
        </label>
        <textarea
          id="preset-description"
          bind:value={presets.exportPresetDescription}
          placeholder={t('Describe what this preset is for...')}
          rows="2"
          class="w-full h-8 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none resize-none"
        ></textarea>
      </div>

      <label class="flex cursor-pointer items-start gap-2 text-xs text-foreground">
        <input
          type="checkbox"
          class="mt-0.5 h-3.5 w-3.5 accent-foreground"
          bind:checked={presets.exportUseLatestVersion}
        />
        <span>
          {t('Always use the latest version of the client')}
          <span class="block text-[0.6875rem] text-muted-foreground">
            {t('Newest saved version when applied, or the default client if this one was deleted.')}
          </span>
        </span>
      </label>

      {#if presets.exportError}
        <p class="text-sm text-stat-leecher">{presets.exportError}</p>
      {/if}
    </div>

    <!-- Footer -->
    <div class="flex justify-end gap-3 p-4 border-t border-border">
      <button
        type="button"
        onclick={() => (presets.showExportDialog = false)}
        class="cursor-pointer border border-border px-2.5 py-1 text-[0.6875rem] font-medium transition-colors hover:bg-muted"
      >
        {t('Cancel')}
      </button>
      <button
        type="button"
        onclick={presets.exportPreset}
        class="cursor-pointer bg-primary px-2.5 py-1 text-[0.6875rem] font-semibold text-primary-foreground transition-colors hover:bg-primary/90"
      >
        {t('Export')}
      </button>
    </div>
  </BaseModal>
{/if}
