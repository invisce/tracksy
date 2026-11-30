<script lang="ts">
  import { artwork } from '../lib/client';
  import type { Track } from '../lib/model';
  let { track, large = false }: { track: Track; large?: boolean } = $props();
  let variant = $derived(track.sleeve ?? [...track.album].reduce((sum, c) => sum + c.charCodeAt(0), 0) % 5);
  let source = $derived(artwork(track.artwork_url));
  let failed = $state('');
</script>
<div class:large class="sleeve sleeve-{variant}" class:preview-art={track.id.startsWith('preview-')} style={track.id.startsWith('preview-') ? `background-position:${(variant % 3) * 50}% ${Math.floor(variant / 3) * 100}%` : ''} aria-hidden="true">
  {#if source && failed !== source}
    <img src={source} alt="" loading="lazy" onerror={e=>failed=e.currentTarget.getAttribute('src') || ''} />
  {:else if !track.id.startsWith('preview-')}
    <span class="cover-initial">{track.album.slice(0, 1)}</span>
  {/if}
</div>


