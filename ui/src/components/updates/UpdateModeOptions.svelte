<script>
  // The update modes offered for the desktop app or the server, with what each one does.
  import { t } from '$lib/i18n/index.js';

  let {
    modes = [],
    value = null,
    target = 'app',
    name = 'update-mode',
    disabled = false,
    onChange = () => {},
  } = $props();

  const labels = $derived({
    auto: {
      title: t('Automatic'),
      text:
        target === 'server'
          ? t('Installs each new version as soon as it is found, then restarts the server.')
          : t('Installs each new version as soon as it is found, then restarts the app.'),
    },
    ask: {
      title: t('Ask'),
      text: t('Offers each new version: nothing is installed without your consent.'),
    },
    notify: {
      title: t('Notify only'),
      text: t('Tells you about new versions, with their release notes: you update yourself.'),
    },
    off: {
      title: t('Off'),
      text: t('Never looks for new versions.'),
    },
  });
</script>

<div class="flex flex-col gap-2" role="radiogroup">
  {#each modes as mode (mode)}
    <label
      class="flex cursor-pointer items-start gap-2 border border-border p-2 text-sm hover:bg-muted/50 has-[:checked]:border-primary"
    >
      <input
        type="radio"
        class="mt-1"
        {name}
        value={mode}
        checked={value === mode}
        {disabled}
        onchange={() => onChange(mode)}
      />
      <span class="flex flex-col">
        <span class="font-medium text-foreground">{labels[mode].title}</span>
        <span class="text-xs text-muted-foreground">{labels[mode].text}</span>
      </span>
    </label>
  {/each}
</div>
