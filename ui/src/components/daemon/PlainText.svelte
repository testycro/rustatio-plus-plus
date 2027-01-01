<script>
  // A sentence of lib/daemon/plain.js: its values stand out.
  let { parts } = $props();
</script>

{#each parts as part, i (i)}{#if part.value || part.strong}<b class="wf-val">
      {part.text}
    </b>{:else}{part.text}{/if}{/each}
