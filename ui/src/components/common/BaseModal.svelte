<script>
  import { cn } from '$lib/core/utils.js';
  import { dialogFocus } from '$lib/core/dialogFocus.js';

  let {
    open = $bindable(false),
    onClose = () => {},
    closeOnBackdrop = true,
    closeOnEscape = true,
    zIndexClass = 'z-[80]',
    maxWidthClass = 'max-w-md',
    panelClass = '',
    overlayClass = '',
    titleId = '',
    children,
  } = $props();

  function requestClose() {
    open = false;
    onClose();
  }

  function handleBackdropClick() {
    if (!closeOnBackdrop) return;
    requestClose();
  }

  function handleOverlayKeydown(event) {
    if (event.key !== 'Escape' || !closeOnEscape) return;
    event.preventDefault();
    requestClose();
  }

  // Keys stay in the dialog (the shortcuts of the page behind do not run), but Escape closes it
  function handlePanelKeydown(event) {
    handleOverlayKeydown(event);
    event.stopPropagation();
  }
</script>

{#if open}
  <div
    class={cn(
      'fixed inset-0 bg-black/50 flex items-center justify-center p-4',
      zIndexClass,
      overlayClass
    )}
    onclick={handleBackdropClick}
    onkeydown={handleOverlayKeydown}
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId || undefined}
    tabindex="-1"
  >
    <div
      class={cn(
        'w-full border border-border bg-card text-card-foreground outline-none',
        maxWidthClass,
        panelClass
      )}
      onclick={event => event.stopPropagation()}
      onkeydown={handlePanelKeydown}
      role="presentation"
      tabindex="-1"
      use:dialogFocus
    >
      {@render children?.()}
    </div>
  </div>
{/if}
