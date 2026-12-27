<script lang="ts">
  const name = 'Cephalopod Coordination Platform';
  const words = name.split(' ');
</script>

<span class="sr-only">{name}</span>
<span aria-hidden="true" class="inline-flex flex-wrap">
  {#each words as word, index (word)}
    <span class="whitespace-nowrap"><span class="font-semibold">{word[0]}</span><span class="unfold text-muted-foreground"><span>{word.slice(1)}{index < words.length - 1 ? ' ' : ''}</span></span></span>
  {/each}
</span>
