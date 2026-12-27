import { get } from 'svelte/store';
import { t } from '$lib/i18n/index.js';
import { instances, activeInstanceId } from '$lib/core/instanceStore.js';
import { sameId } from '$lib/core/utils.js';
import { api } from '$lib/api.js';
import { builtInPresets } from '$lib/presets/index.js';
import {
  getDefaultPreset,
  getDefaultPresetId,
  setDefaultPreset,
  clearDefaultPreset,
  refreshDefaultPreset,
} from '$lib/presets/defaultPreset.js';
import {
  buildCustomPreset,
  buildPresetExportData,
  normalizePreset,
  normalizePresets,
  presetInstanceSettings,
  sanitizePresetSettings,
} from '$lib/presets/customPreset.js';
import { buildDuplicatedPreset } from '$lib/presets/presetEditor.js';
import { applyPresetClientFallback, inspectPresetClient } from '$lib/presets/presetClientCheck.js';
import { getClientCatalog, setClientCatalog } from '$lib/clients/clientCatalog.js';

// Check if running in Tauri
const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

// State of the Presets tab of the settings and of its dialogs (save, export, import, edit)
export function createPresetManager() {
  // Subscribe to stores for reactivity
  let currentInstances = $state([]);
  let currentActiveId = $state(null);

  instances.subscribe(value => (currentInstances = value));
  activeInstanceId.subscribe(value => (currentActiveId = value));

  let customPresets = $state([]);

  // Default preset state
  let defaultPresetId = $state(getDefaultPresetId());
  let defaultPresetName = $state(getDefaultPreset()?.name || t('Rustatio++ defaults'));

  // Client definitions shown in the preset cards (names and default ports)
  let summaryDefinitions = $state(getClientCatalog());

  async function loadPresetState() {
    summaryDefinitions = await installedClients();
    try {
      customPresets = normalizePresets((await api.listCustomPresets()) || []);
      const preset = await refreshDefaultPreset();
      defaultPresetId = preset?.id || null;
      defaultPresetName = preset?.name || t('Rustatio++ defaults');
    } catch (e) {
      console.warn('Failed to load preset state:', e);
    }
  }

  async function setAsDefault(preset) {
    await setDefaultPreset(preset);
    defaultPresetId = preset.id;
    defaultPresetName = preset.name || t('Unnamed preset');
  }

  async function clearDefault() {
    await clearDefaultPreset();
    defaultPresetId = null;
    defaultPresetName = t('Rustatio++ defaults');
  }

  // Check if a preset matches the current instance settings
  function isPresetApplied(preset, instance) {
    if (!instance) return false;

    // Compare all settings in the preset with the instance
    for (const [key, value] of Object.entries(presetInstanceSettings(preset.settings))) {
      // Handle numeric comparisons with tolerance for floating point
      if (typeof value === 'number' && typeof instance[key] === 'number') {
        if (Math.abs(instance[key] - value) > 0.001) return false;
      } else if (instance[key] !== value) {
        return false;
      }
    }
    return true;
  }

  // Reactive check for applied presets - updates when instances or customPresets change
  let appliedPresetId = $derived.by(() => {
    // Access all reactive dependencies explicitly
    const instances = currentInstances;
    const activeId = currentActiveId;
    const custom = customPresets; // Must access to make reactive

    if (!instances || activeId === null) return null;

    const instance = instances.find(i => sameId(i.id, activeId));
    if (!instance) return null;

    // Check built-in presets
    for (const preset of builtInPresets) {
      if (isPresetApplied(preset, instance)) return preset.id;
    }
    // Check custom presets
    for (const preset of custom) {
      if (isPresetApplied(preset, instance)) return preset.id;
    }
    return null;
  });

  // Export current config as a custom preset
  let exportError = $state('');
  let exportSuccess = $state('');
  let showExportDialog = $state(false);
  let showSaveDialog = $state(false);
  let exportPresetName = $state('');
  let exportPresetDescription = $state('');
  // Custom presets follow the client updates by default (like the built-in presets)
  let exportUseLatestVersion = $state(true);

  function getActiveInstanceOrThrow() {
    const active = get(activeInstanceId);
    if (active === null) {
      throw new Error(t('No active instance. Select an instance first.'));
    }

    const currentItems = get(instances);
    const instance = currentItems.find(i => sameId(i.id, active));
    if (!instance) {
      throw new Error(t('Instance not found.'));
    }

    return instance;
  }

  function resetPresetDialog() {
    exportError = '';
    exportSuccess = '';
    exportPresetName = '';
    exportPresetDescription = '';
    exportUseLatestVersion = true;
  }

  function openSaveDialog() {
    resetPresetDialog();

    try {
      getActiveInstanceOrThrow();
      showSaveDialog = true;
    } catch (err) {
      exportError = err.message;
    }
  }

  function openExportDialog() {
    resetPresetDialog();

    try {
      getActiveInstanceOrThrow();
      showExportDialog = true;
    } catch (err) {
      exportError = err.message;
    }
  }

  async function savePreset(setDefault = false) {
    exportError = '';
    exportSuccess = '';

    try {
      const instance = getActiveInstanceOrThrow();
      const preset = buildCustomPreset(instance, {
        name: exportPresetName,
        description: exportPresetDescription,
        useLatestClientVersion: exportUseLatestVersion,
      });

      await api.upsertCustomPreset(preset);
      customPresets = [...customPresets.filter(p => p.id !== preset.id), preset];

      if (setDefault) {
        await setAsDefault(preset);
      }

      exportSuccess = setDefault
        ? t('Preset "{name}" saved and set as default', { name: preset.name })
        : t('Preset "{name}" saved successfully', { name: preset.name });
      showSaveDialog = false;
    } catch (err) {
      exportError = err.message;
    }
  }

  async function exportPreset() {
    exportError = '';
    exportSuccess = '';
    let presetData;

    try {
      const instance = getActiveInstanceOrThrow();
      presetData = buildPresetExportData(instance, {
        name: exportPresetName,
        description: exportPresetDescription,
        useLatestClientVersion: exportUseLatestVersion,
      });
    } catch (err) {
      exportError = err.message;
      return;
    }

    // Create a safe filename from the preset name
    const safeFilename = presetData.name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-|-$/g, '');
    const defaultFilename = `rustatio-preset-${safeFilename || 'custom'}.json`;
    const jsonString = JSON.stringify(presetData, null, 2);

    if (isTauri) {
      // Use Tauri save dialog + write_file command
      try {
        const { save } = await import('@tauri-apps/plugin-dialog');
        const filePath = await save({
          defaultPath: defaultFilename,
          filters: [{ name: 'JSON', extensions: ['json'] }],
        });

        if (filePath) {
          const { invoke } = await import('@tauri-apps/api/core');
          await invoke('write_file', { path: filePath, contents: jsonString });
          exportSuccess = t('Config exported successfully');
          showExportDialog = false;
        }
      } catch (err) {
        console.error('Export failed:', err);
        // Tauri commands reject with a plain string, not an Error
        exportError = t('Export failed: {value}', { value: err?.message ?? err });
      }
    } else {
      // Browser: use download with suggested filename
      try {
        const blob = new Blob([jsonString], { type: 'application/json' });
        const url = URL.createObjectURL(blob);

        const a = document.createElement('a');
        a.href = url;
        a.download = defaultFilename;
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
        URL.revokeObjectURL(url);

        exportSuccess = t('Config exported successfully');
        showExportDialog = false;
      } catch (err) {
        console.error('Export failed:', err);
        exportError = t('Export failed: {value}', { value: err?.message ?? err });
      }
    }
  }

  // Import preset from file
  let importError = $state('');
  let importSuccess = $state('');

  // The client of an imported preset must be installed: otherwise the user is warned and the
  // preset can be imported with the default client instead
  let clientFallbackOpen = $state(false);
  let clientFallbackProblem = $state(null);
  let clientFallbackResolve = null;

  function askClientFallback(problem) {
    clientFallbackProblem = problem;
    clientFallbackOpen = true;
    return new Promise(resolve => {
      clientFallbackResolve = resolve;
    });
  }

  function answerClientFallback(accepted) {
    clientFallbackResolve?.(accepted);
    clientFallbackResolve = null;
  }

  async function installedClients() {
    try {
      const definitions = (await api.listClientDefinitions()) || [];
      setClientCatalog(definitions);
      return definitions;
    } catch (err) {
      console.warn('Failed to load the clients to check the preset:', err);
      return getClientCatalog();
    }
  }

  async function handleFileImport(event) {
    const file = event.target.files?.[0];
    if (!file) return;

    importError = '';
    importSuccess = '';

    try {
      const text = await file.text();
      const data = JSON.parse(text);

      // Validate preset structure
      if (
        data?.type !== 'rustatio-preset' ||
        !data.settings ||
        typeof data.settings !== 'object' ||
        Array.isArray(data.settings)
      ) {
        throw new Error(t('Invalid preset file format'));
      }

      // Only the known settings: the file may come from anyone
      let presetSettings = sanitizePresetSettings(data.settings);

      const problem = inspectPresetClient(presetSettings, await installedClients());
      if (problem) {
        const accepted = await askClientFallback(problem);
        if (!accepted) {
          importError = t('Import cancelled: the client of the preset is not available.');
          return;
        }
        presetSettings = applyPresetClientFallback(presetSettings, problem);
      }

      // Create custom preset object
      const newPreset = normalizePreset({
        id: `custom-${Date.now()}`,
        name: (typeof data.name === 'string' && data.name.trim()) || t('Imported Preset'),
        description:
          (typeof data.description === 'string' && data.description) || t('Imported custom preset'),
        icon: (typeof data.icon === 'string' && data.icon) || 'folder',
        custom: true,
        created_at: data.created_at || data.createdAt || new Date().toISOString(),
        settings: presetSettings,
      });

      // Add to custom presets
      await api.upsertCustomPreset(newPreset);
      customPresets = [...customPresets.filter(p => p.id !== newPreset.id), newPreset];

      const usedClient =
        `${newPreset.settings.selectedClient} ${newPreset.settings.selectedClientVersion ?? ''}`.trim();
      importSuccess = problem
        ? t('Preset "{name}" imported with {usedClient}', { name: newPreset.name, usedClient })
        : t('Preset "{name}" imported successfully', { name: newPreset.name });
    } catch (err) {
      importError = t('Failed to import: {message}', { message: err.message });
    } finally {
      // Reset file input
      event.target.value = '';
    }
  }

  // Edit a custom preset
  let showEditDialog = $state(false);
  let editingPreset = $state(null);

  // Client definitions given to the editor (versions of each client). Loaded when it opens: the
  // catalog may still be empty if no preset was applied or imported before.
  let editorDefinitions = $state([]);

  async function openEditPreset(preset) {
    editorDefinitions = await installedClients();
    editingPreset = preset;
    showEditDialog = true;
  }

  // Copy of a preset (custom or built-in) saved as a custom preset, opened right away in the
  // editor to give it its own settings. The copy is not made the default preset.
  async function duplicatePreset(preset) {
    try {
      const copy = buildDuplicatedPreset(preset, {
        existingNames: customPresets.map(item => item.name),
      });
      await api.upsertCustomPreset(copy);
      customPresets = [...customPresets, copy];
      openEditPreset(copy);
    } catch (err) {
      console.error('Failed to duplicate preset:', err);
      alert(err?.message || t('Failed to duplicate preset'));
    }
  }

  async function saveEditedPreset(edited) {
    await api.upsertCustomPreset(edited);
    customPresets = customPresets.map(item => (item.id === edited.id ? edited : item));

    // The default preset is a copy of the preset it was made from: refresh it so that the
    // torrents added from now on (manually or by the watch folder) use the edited settings
    if (defaultPresetId === edited.id) {
      await setAsDefault(edited);
    }
  }

  async function deleteCustomPreset(presetId) {
    await api.deleteCustomPreset(presetId);
    customPresets = customPresets.filter(p => p.id !== presetId);
    if (defaultPresetId === presetId) {
      await clearDefault();
    }
  }

  return {
    get customPresets() {
      return customPresets;
    },
    set customPresets(value) {
      customPresets = value;
    },
    get defaultPresetId() {
      return defaultPresetId;
    },
    set defaultPresetId(value) {
      defaultPresetId = value;
    },
    get defaultPresetName() {
      return defaultPresetName;
    },
    set defaultPresetName(value) {
      defaultPresetName = value;
    },
    get summaryDefinitions() {
      return summaryDefinitions;
    },
    set summaryDefinitions(value) {
      summaryDefinitions = value;
    },
    get exportError() {
      return exportError;
    },
    set exportError(value) {
      exportError = value;
    },
    get exportSuccess() {
      return exportSuccess;
    },
    set exportSuccess(value) {
      exportSuccess = value;
    },
    get showExportDialog() {
      return showExportDialog;
    },
    set showExportDialog(value) {
      showExportDialog = value;
    },
    get showSaveDialog() {
      return showSaveDialog;
    },
    set showSaveDialog(value) {
      showSaveDialog = value;
    },
    get exportPresetName() {
      return exportPresetName;
    },
    set exportPresetName(value) {
      exportPresetName = value;
    },
    get exportPresetDescription() {
      return exportPresetDescription;
    },
    set exportPresetDescription(value) {
      exportPresetDescription = value;
    },
    get exportUseLatestVersion() {
      return exportUseLatestVersion;
    },
    set exportUseLatestVersion(value) {
      exportUseLatestVersion = value;
    },
    get importError() {
      return importError;
    },
    set importError(value) {
      importError = value;
    },
    get importSuccess() {
      return importSuccess;
    },
    set importSuccess(value) {
      importSuccess = value;
    },
    get clientFallbackOpen() {
      return clientFallbackOpen;
    },
    set clientFallbackOpen(value) {
      clientFallbackOpen = value;
    },
    get clientFallbackProblem() {
      return clientFallbackProblem;
    },
    set clientFallbackProblem(value) {
      clientFallbackProblem = value;
    },
    get showEditDialog() {
      return showEditDialog;
    },
    set showEditDialog(value) {
      showEditDialog = value;
    },
    get editingPreset() {
      return editingPreset;
    },
    set editingPreset(value) {
      editingPreset = value;
    },
    get editorDefinitions() {
      return editorDefinitions;
    },
    set editorDefinitions(value) {
      editorDefinitions = value;
    },
    get appliedPresetId() {
      return appliedPresetId;
    },
    loadPresetState,
    setAsDefault,
    clearDefault,
    openSaveDialog,
    openExportDialog,
    savePreset,
    exportPreset,
    answerClientFallback,
    handleFileImport,
    openEditPreset,
    duplicatePreset,
    saveEditedPreset,
    deleteCustomPreset,
  };
}
