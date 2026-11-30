<script lang="ts">
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import type { SearchEntry } from '../lib/search';
  let { entries, selected = $bindable(0), onselect }: { entries: SearchEntry[]; selected?: number; onselect: (i: number) => void } = $props();
</script>

<section id="search-drawer" class="search-drawer" aria-label="Search results">
  <header><h2>Search</h2><p>Tracks, artists, albums and commands <span>↑ ↓ to navigate · Enter to select · Esc to close</span></p></header>
  <div id="command-results" role="listbox" aria-label="Matching tracks and commands">
    {#each entries as item, i (item.id)}
      <button id={'command-'+i} role="option" aria-selected={selected === i} class:highlight={selected === i} onpointermove={() => selected = i} onclick={() => onselect(i)}><ArrowUpRight size={17}/><span><strong>{item.title}</strong><small>{item.detail}</small></span><kbd>{item.key}</kbd></button>
    {/each}
    {#if !entries.length}<p class="palette-none">No matches. Try an artist, track, or workspace.</p>{/if}
  </div>
</section>
