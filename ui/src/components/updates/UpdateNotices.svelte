<script>
  // Update alerts, stacked in the bottom right corner: the desktop app, the server behind the UI
  // and the client catalog, each accepted or put off on its own.
  import UpdateChecker from '../common/UpdateChecker.svelte';
  import ClientUpdatesNotice from './ClientUpdatesNotice.svelte';
  import ServerUpdateNotice from './ServerUpdateNotice.svelte';
  import UpdateModeDialog from './UpdateModeDialog.svelte';

  // `ready`: the UI is connected (and signed in), so the server can be asked
  let { ready = false, serverMode = false, onClientsUpdated = async () => {} } = $props();
</script>

<div
  class="pointer-events-none fixed bottom-10 right-3 z-50 flex w-96 max-w-[calc(100vw-1.5rem)] flex-col items-end gap-2"
>
  <UpdateChecker />
  {#if ready && serverMode}
    <ServerUpdateNotice />
  {/if}
  {#if ready}
    <ClientUpdatesNotice onApplied={onClientsUpdated} />
  {/if}
</div>

{#if ready}
  <UpdateModeDialog {serverMode} />
{/if}
