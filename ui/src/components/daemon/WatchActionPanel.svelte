<script>
  // Properties of a watcher action block: when it acts, for how long, and its settings.
  import { t } from '$lib/daemon/i18n.svelte.js';
  import { words } from '$lib/daemon/plain.js';
  import { field } from '$lib/daemon/ui.js';

  let { data, edit, enterField } = $props();
  const MAIN = [
    ['strikes', 'w_detect', 'wr_strikes_hint'],
    ['window', 'w_window', 'wr_window_hint'],
    ['duration', 'w_duration', 'wr_duration_hint'],
  ];
  const MORE = [
    ['announce', 'w_announce', 'wr_announce_hint'],
    ['announce_on', 'w_announce_on', 'wr_announce_on_hint'],
    ['reset_on', 'w_reset_on', 'wr_reset_on_hint'],
  ];
</script>

{#snippet setting([key, title, hint])}
  <label class="mb-2 block text-xs">
    {words[title]}
    <input
      type="text"
      class="{field} mt-1 w-full"
      value={data[key]}
      title={t(hint)}
      onfocus={enterField}
      oninput={e => edit({ [key]: e.currentTarget.value })}
    />
  </label>
{/snippet}

{#each MAIN as item (item[0])}{@render setting(item)}{/each}
<label class="mb-2 block text-xs">
  {data.action === 'addtags' ? words.tags_label : words.w_tags}
  <input
    type="text"
    class="{field} mt-1 w-full"
    value={data.tags}
    placeholder={data.action === 'addtags' ? t('wr_ph_tags') : 'Err {time}'}
    onfocus={enterField}
    oninput={e => edit({ tags: e.currentTarget.value })}
  />
  <span class="mt-0.5 block text-muted-foreground">{words.w_tags_hint}</span>
</label>
<details class="wf-more-box">
  <summary>{words.advanced}</summary>
  {#each MORE as item (item[0])}{@render setting(item)}{/each}
</details>
