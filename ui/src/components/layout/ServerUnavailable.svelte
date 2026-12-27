<script>
  import { t } from '$lib/i18n/index.js';
  import { onMount } from 'svelte';
  import { ServerOff } from '@lucide/svelte';
  import { getRemoteServer } from '$lib/api.js';
  import { setActiveServer } from '$lib/core/servers.js';
  import { initializeTheme } from '$lib/themes/themeStore.svelte.js';
  import Button from '$lib/components/ui/button.svelte';

  // Shown instead of the app when the remote server of the desktop app does not answer
  let { onOpenServers } = $props();

  const server = getRemoteServer();

  onMount(initializeTheme);

  function useThisComputer() {
    setActiveServer(null);
    window.location.reload();
  }
</script>

<main class="flex min-h-screen items-center justify-center bg-background p-4">
  <div class="w-full max-w-md text-center" role="alert">
    <ServerOff size={28} class="mx-auto mb-3 text-stat-leecher" aria-hidden="true" />
    <h1 class="text-sm font-semibold text-foreground">
      {t("Can't reach {name}", { name: server?.name ?? '' })}
    </h1>
    <p class="mt-2 break-words text-xs leading-5 text-muted-foreground">
      {t(
        '{url} did not answer. Check that the server is running and that this computer is on the same network or VPN.',
        { url: server?.url ?? '' }
      )}
    </p>
    <div class="mt-5 flex flex-wrap justify-center gap-2">
      <Button onclick={() => window.location.reload()}>{t('Try again')}</Button>
      <Button variant="secondary" onclick={onOpenServers}>{t('Servers')}</Button>
      <Button variant="secondary" onclick={useThisComputer}>{t('Use this computer')}</Button>
    </div>
  </div>
</main>
