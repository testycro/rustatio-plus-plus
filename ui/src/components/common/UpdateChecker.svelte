<script>
  // Updates of the desktop app. The mode chosen by the user (at first launch or in the
  // settings) decides: auto installs a new release at once, ask offers it, notify only tells,
  // off never checks. Checks run at launch, then every 12 hours. A copy installed from its
  // .deb or .rpm package installs the new one with the password of an administrator: auto only
  // downloads it, and the password is asked after a click.
  import { t } from '$lib/i18n/index.js';
  import { onMount, untrack } from 'svelte';
  import Button from '$lib/components/ui/button.svelte';
  import { devLog } from '$lib/core/devLog.js';
  import { fetchLatestRelease } from '$lib/core/latestRelease.js';
  import { isNewerVersion } from '$lib/core/versions.js';
  import { openExternal } from '$lib/core/openExternal.js';
  import { startUpdateSchedule } from '$lib/core/updateSchedule.js';
  import { effectiveMode, releaseNotesUrl } from '$lib/core/updateModes.js';
  import {
    installFailure,
    packageTypeOf,
    packageUrl,
    updateWayOf,
  } from '$lib/core/appUpdateWay.js';
  import {
    desktopUpdates,
    desktopUpdateModes,
    isDesktop,
    isPortable,
  } from '$lib/core/desktopUpdateMode.svelte.js';
  import { X } from '@lucide/svelte';

  let updateAvailable = $state(false);
  let updateVersion = $state('');
  let currentVersion = $state('');
  let checking = $state(false);
  let installing = $state(false);
  let progress = $state(null);
  let error = $state('');
  // How this copy updates itself (see updateWayOf) and the package of a manual download
  let updateWay = $state('manual');
  let packageType = $state('deb');
  let downloadUrl = $state('');
  // Update object of the Tauri updater, kept to install without checking again
  let pending = $state.raw(null);
  // .deb/.rpm: the version whose package is downloaded, and the step of its install
  // (downloading, then the prompt of the administrator password)
  let packageReady = $state('');
  let packageStep = $state('');
  // Only the check at launch shows that it is running: the ones every 12 hours stay silent
  let firstCheck = true;
  let ready = false;

  const mode = $derived(effectiveMode(desktopUpdates.mode, desktopUpdateModes));
  // Installed by the updater of the app (Windows, macOS, AppImage)
  const selfInstall = $derived(updateWay === 'updater' && pending !== null);
  // Installed from its .deb or .rpm package: the app installs the new one, with the password
  // of an administrator
  const packageInstall = $derived(updateWay === 'package' && pending !== null);
  const notesUrl = $derived(updateVersion ? releaseNotesUrl(updateVersion) : '');

  async function resolveLinuxPackageType() {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const detected = await invoke('detect_linux_package_type');
      if (detected === 'rpm' || detected === 'deb') {
        return detected;
      }
    } catch (e) {
      console.error('Failed to detect Linux package type:', e);
    }

    return 'unknown';
  }

  async function detectInstallMethod() {
    if (isPortable) {
      updateWay = 'portable';
      return;
    }

    try {
      const { platform } = await import('@tauri-apps/plugin-os');
      const { invoke } = await import('@tauri-apps/api/core');
      // The bundle the updater sees (deb, rpm, appimage...), written into each package
      const bundle = await invoke('app_bundle_type').catch(() => null);
      updateWay = updateWayOf({ platform: platform(), bundle });
      if (updateWay === 'package' || updateWay === 'manual') {
        packageType = packageTypeOf(bundle, await resolveLinuxPackageType());
      }
    } catch (e) {
      console.error('Failed to detect install method:', e);
      // Default to auto-updatable on error (safer for Windows/macOS)
      updateWay = 'updater';
    }
  }

  function found(version, current) {
    const isNew = version !== updateVersion;
    updateVersion = version;
    currentVersion = current;
    if (isNew) error = '';
    if (mode === 'auto' && selfInstall) {
      install();
    } else if (mode === 'auto' && packageInstall) {
      // Downloaded at once; the password is only asked after a click
      updateAvailable = true;
      downloadPackage();
    } else {
      updateAvailable = true;
    }
  }

  async function checkForUpdates() {
    if (!isDesktop || installing || mode === 'off') return;
    if (isPortable) {
      await checkLatestRelease();
      return;
    }

    checking = firstCheck;
    firstCheck = false;

    try {
      const { check } = await import('@tauri-apps/plugin-updater');
      const update = await check();

      if (update?.available) {
        // Each check holds a resource of the updater: free the previous one
        if (pending && pending !== update) {
          pending.close?.().catch(e => console.error('Failed to release update:', e));
        }
        pending = update;
        devLog('log', `Update available: ${update.currentVersion} -> ${update.version}`);
        // The package can also be downloaded by hand
        if (updateWay !== 'updater') {
          await prepareManualDownload(update.version);
        }
        found(update.version, update.currentVersion);
      } else {
        devLog('log', 'No updates available');
      }
    } catch (e) {
      console.error('Failed to check for updates:', e);

      // Check if this is the known Linux non-AppImage error
      const errorMsg = `${e}`;
      if (
        errorMsg.includes('updater on this Linux') ||
        errorMsg.includes('invalid updater binary format')
      ) {
        // The updater cannot handle this copy: the package is downloaded by hand
        devLog('log', 'Using manual update check for package installation');
        pending = null;
        await checkLatestRelease();
      }
    } finally {
      checking = false;
    }
  }

  // Version of the latest release, for the editions the updater does not handle
  async function checkLatestRelease() {
    try {
      const [{ getVersion }, latest] = await Promise.all([
        import('@tauri-apps/api/app'),
        fetchLatestRelease(),
      ]);
      const current = await getVersion();
      if (!isNewerVersion(latest.version, current)) return;
      if (isPortable) {
        downloadUrl = latest.url;
      } else {
        await prepareManualDownload(latest.version);
      }
      found(latest.version, current);
    } catch (e) {
      console.error('Failed to check for updates:', e);
    }
  }

  async function prepareManualDownload(version) {
    const { arch } = await import('@tauri-apps/plugin-os');
    downloadUrl = packageUrl(packageType, version, arch());
  }

  function downloadManually() {
    if (downloadUrl) {
      openExternal(downloadUrl).catch(e => console.error('Failed to open the download:', e));
    }
  }

  function onDownloadEvent(event, totals) {
    if (event.event === 'Started') {
      totals.total = event.data.contentLength ?? 0;
    } else if (event.event === 'Progress') {
      totals.received += event.data.chunkLength;
      progress = totals.total
        ? Math.min(100, Math.floor((totals.received * 100) / totals.total))
        : null;
    } else if (event.event === 'Finished') {
      progress = 100;
    }
  }

  // Downloads the package of the new version (its signature is checked), without installing it
  async function downloadPackage() {
    if (packageReady === updateVersion) return true;
    if (packageStep) return false;
    packageStep = 'downloading';
    error = '';
    progress = null;
    const totals = { total: 0, received: 0 };
    try {
      const { invoke, Channel } = await import('@tauri-apps/api/core');
      const onEvent = new Channel();
      onEvent.onmessage = event => onDownloadEvent(event, totals);
      packageReady = await invoke('download_package_update', { onEvent });
      return true;
    } catch (e) {
      console.error('Failed to download the update:', e);
      error = t('Failed to download the update: {e}', { e });
      return false;
    } finally {
      packageStep = '';
    }
  }

  // Cancelled or failed: what happened, and what is left to do
  function failureText({ code, detail }) {
    switch (code) {
      case 'cancelled':
        return t('The installation was cancelled. Install it later, or download the package.');
      case 'no_admin_prompt':
        return t(
          'No administrator prompt was found (pkexec, zenity or kdialog). Download the package and install it with your package manager.'
        );
      case 'not_authorized':
        return t('The administrator password was refused. Try again, or download the package.');
      case 'package_manager':
        return t(
          'The package manager could not install the update ({detail}). Download the package and install it by hand.',
          { detail }
        );
      default:
        return t('Failed to install update: {e}', { e: detail });
    }
  }

  // Installs the package: the prompt of the administrator password shows up now, then the app
  // restarts. Cancelled or failed, the app goes on and the package can be downloaded by hand.
  async function installPackage() {
    if (installing || packageStep) return;
    if (!(await downloadPackage())) return;
    installing = true;
    packageStep = 'authorizing';
    error = '';
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('install_package_update');
      devLog('log', 'Package installed, relaunching...');
      const process = await import('@tauri-apps/plugin-process');
      await process.relaunch();
    } catch (e) {
      console.error('Failed to install the package:', e);
      error = failureText(installFailure(e));
      installing = false;
      packageStep = '';
    }
  }

  async function install() {
    if (installing) return;

    if (packageInstall) {
      await installPackage();
      return;
    }

    // The portable edition and the packages the app cannot install are updated outside it
    if (!selfInstall) {
      if (downloadUrl) await openExternal(downloadUrl);
      return;
    }

    installing = true;
    updateAvailable = true;
    error = '';
    progress = null;
    const totals = { total: 0, received: 0 };

    try {
      const process = await import('@tauri-apps/plugin-process');
      await pending.download(event => onDownloadEvent(event, totals));
      // On Windows the installer ends the app at once: save the instances first
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('save_state_before_update').catch(e =>
        console.error('Failed to save the state before the update:', e)
      );
      await pending.install();

      devLog('log', 'Update downloaded and installed, relaunching...');
      await process.relaunch();
    } catch (e) {
      console.error('Failed to download and install update:', e);
      error = t('Failed to install update: {e}', { e });
      installing = false;
    }
  }

  function openNotes() {
    openExternal(notesUrl).catch(e => console.error('Failed to open the release notes:', e));
  }

  // Asked again at the next launch or after 12 hours
  function dismissUpdate() {
    updateAvailable = false;
  }

  // A new mode applies at once: off hides the alert, auto installs what was found, and leaving
  // off checks again
  let lastMode = null;
  $effect(() => {
    const current = mode;
    const previous = lastMode;
    lastMode = current;
    if (!ready || previous === null || current === previous) return;
    // Only the mode starts this: what the actions read must not run it again
    untrack(() => {
      if (current === 'off') {
        if (!installing) updateAvailable = false;
      } else if (current === 'auto' && updateVersion && selfInstall) {
        install();
      } else if (current === 'auto' && updateVersion && packageInstall) {
        downloadPackage();
      } else if (previous === 'off') {
        checkForUpdates();
      }
    });
  });

  // Check for updates at launch, then every 12 hours
  onMount(() => {
    if (!isDesktop) return undefined;
    let stop = () => {};
    let stopped = false;
    detectInstallMethod().then(() => {
      ready = true;
      if (!stopped) stop = startUpdateSchedule(checkForUpdates);
    });
    return () => {
      stopped = true;
      stop();
    };
  });
</script>

{#if isDesktop && updateAvailable && (mode !== 'off' || installing)}
  <div
    class="pointer-events-auto w-full border border-border bg-card p-3"
    role="alertdialog"
    aria-labelledby="app-update-title"
  >
    <div class="flex flex-col gap-3">
      <div class="flex items-start justify-between">
        <div>
          <h3 id="app-update-title" class="font-semibold text-foreground">
            {installing ? t('Installing the update') : t('Update Available')}
          </h3>
          <p class="text-sm text-muted-foreground mt-1">
            {t('Version {updateVersion} is available', { updateVersion })}
          </p>
          <p class="text-xs text-muted-foreground">
            {t('Current version: {currentVersion}', { currentVersion })}
          </p>
          {#if mode !== 'notify' && !installing}
            <button
              onclick={openNotes}
              class="mt-1 text-xs text-foreground underline underline-offset-2 hover:text-primary"
            >
              {t('Release notes')}
            </button>
          {/if}
        </div>
        {#if !installing}
          <button
            onclick={dismissUpdate}
            class="text-muted-foreground hover:text-foreground"
            aria-label={t('Dismiss')}
          >
            <X size={20} />
          </button>
        {/if}
      </div>

      {#if packageStep === 'authorizing'}
        <p class="text-xs text-muted-foreground">
          {t(
            'Enter the password of an administrator in the window that opened. Rustatio++ restarts by itself when it is done.'
          )}
        </p>
      {:else if installing || packageStep === 'downloading'}
        <div class="flex flex-col gap-1">
          <div class="h-1.5 w-full overflow-hidden bg-muted">
            <div
              class="h-full bg-primary transition-[width]"
              style="width: {progress ?? 15}%"
            ></div>
          </div>
          <p class="text-xs text-muted-foreground">
            {progress === null
              ? t('Downloading...')
              : t('Downloading... {progress}%', { progress })}
            {#if installing}
              {t('Rustatio++ restarts by itself when it is done.')}
            {/if}
          </p>
        </div>
      {/if}

      {#if error}
        <p class="text-sm text-destructive" role="alert">{error}</p>
      {/if}

      <div class="flex gap-2">
        {#if mode === 'notify' || installing}
          <Button onclick={openNotes} variant={installing ? 'outline' : 'default'} class="flex-1">
            {t('Release notes')}
          </Button>
        {:else if packageInstall}
          <Button onclick={installPackage} disabled={packageStep !== ''} class="flex-1">
            {packageReady === updateVersion ? t('Install and restart') : t('Install now')}
          </Button>
        {:else}
          <Button onclick={install} class="flex-1">
            {#if updateWay === 'manual'}
              {t('Download (.{installMethod})', { installMethod: packageType })}
            {:else}
              {t('Update Now')}
            {/if}
          </Button>
        {/if}
        {#if !installing}
          <Button onclick={dismissUpdate} variant="outline">{t('Later')}</Button>
        {/if}
      </div>

      {#if !installing && packageInstall && mode !== 'notify'}
        <p class="text-xs text-muted-foreground">
          {packageReady === updateVersion ? t('The package is downloaded and checked.') : ''}
          {t('Installing it asks for the password of an administrator.')}
          {#if downloadUrl}
            <button
              onclick={downloadManually}
              class="text-foreground underline underline-offset-2 hover:text-primary"
            >
              {t('Download the package (.{installMethod})', { installMethod: packageType })}
            </button>
          {/if}
        </p>
      {:else if !installing && updateWay === 'manual' && mode !== 'notify'}
        <p class="text-xs text-muted-foreground">
          {t('The package will be downloaded. Install it with your package manager.')}
        </p>
      {:else if !installing && updateWay === 'portable'}
        <p class="text-xs text-muted-foreground">
          {t('Download the new ZIP and extract it over this folder: your data is kept.')}
        </p>
      {/if}
    </div>
  </div>
{/if}

{#if isDesktop && !updateAvailable && checking}
  <div class="pointer-events-auto border border-border bg-card p-3">
    <p class="text-sm text-muted-foreground">{t('Checking for updates...')}</p>
  </div>
{/if}
