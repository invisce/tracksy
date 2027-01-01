<script lang="ts">
  import { artwork } from '../lib/client';
  import type { Track } from '../lib/model';
  let { track, large = false }: { track: Track; large?: boolean } = $props();
  let variant = $derived(track.sleeve ?? [...track.album].reduce((sum, c) => sum + c.charCodeAt(0), 0) % 5);
  function thumbOf(path:string){const slash=Math.max(path.lastIndexOf('/'),path.lastIndexOf('\\'));const dot=path.lastIndexOf('.');return dot>slash+1?path.slice(0,dot)+'.thumb.webp':'';}
  let failed = $state('');
  let retried = $state<string|null>(null);
  let full = $derived(artwork(track.artwork_url));
  let thumb = $derived(large || !track.artwork_url ? '' : artwork(thumbOf(track.artwork_url)));
  let source = $derived(thumb && retried !== track.artwork_url ? thumb : full);
</script>
<div class:large class="sleeve sleeve-{variant}" class:preview-art={track.id.startsWith('preview-')} style={track.id.startsWith('preview-') ? `background-position:${(variant % 3) * 50}% ${Math.floor(variant / 3) * 100}%` : ''} aria-hidden="true">
  {#if source && failed !== source}
    <img src={source} alt="" loading="lazy" onerror={e=>{const src=e.currentTarget.getAttribute('src') || '';if(thumb && thumb!==full && retried!==track.artwork_url && src===thumb)retried=track.artwork_url;else failed=src;}} />
  {:else if !track.id.startsWith('preview-')}
    <span class="cover-initial">{track.album.slice(0, 1)}</span>
  {/if}
</div>


