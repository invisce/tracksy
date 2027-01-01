<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Tween } from 'svelte/motion';
  import { cubicOut } from 'svelte/easing';
  import { motionDuration } from '../lib/motion';
  import Heart from '@lucide/svelte/icons/heart';
import Play from '@lucide/svelte/icons/play';
import Plus from '@lucide/svelte/icons/plus';
import Disc3 from '@lucide/svelte/icons/disc-3';
import ArrowDown from '@lucide/svelte/icons/arrow-down';
import FolderPlus from '@lucide/svelte/icons/folder-plus';
import SearchX from '@lucide/svelte/icons/search-x';
import Check from '@lucide/svelte/icons/check';
  import Sleeve from './Sleeve.svelte';
  import { formatTime, drawerWindow, libraryRows, collectionSummary, formatBytes, type Track, type Session } from '../lib/model';
  let { tracks, active, favorites, lens, scroll = $bindable(0), scrollRoot, onplay, onqueue, onfavorite, oncontext, onimport, groupBy = 'none', details = false, density = 'comfortable', ratings = {}, selection = [], onselect = () => {}, ontrackdrag = () => {}, actionTrack = null, actions }:
    { tracks: Track[]; active?: string; favorites: string[]; lens: string; scroll?: number; scrollRoot?: HTMLElement; onplay: (t: Track) => void; onqueue: (t: Track) => void; onfavorite: (id: string) => void; oncontext: (e: MouseEvent, t: Track) => void; onimport: () => void; groupBy?: Session['groupBy']; details?: boolean; density?: 'comfortable'|'compact'; ratings?: Record<string,number>; selection?: string[]; onselect?: (id: string) => void; ontrackdrag?: (e:DragEvent,t:Track)=>void; actionTrack?: Track|null; actions?: Snippet<[Track]> } = $props();
  function drag(e:DragEvent,track:Track){if(!e.dataTransfer)return;e.dataTransfer.setData('tracksy/track',track.id);e.dataTransfer.effectAllowed='copy';ontrackdrag(e,track);}
  let height = $state(500);
  let viewport = $state<HTMLDivElement>();
  let collapsed = $state(new Set<string>());
  let rows = $derived(libraryRows(tracks, groupBy, collapsed));
  let rowHeight = $derived(density==='compact' ? details ? 50 : 40 : details ? 58 : 48);
  let offset = $state(0);
  let synced = 0;
  let drawerTrack = $state<Track|null>(null), naturalHeight = $state(0);
  const expansion = new Tween(0,{duration:()=>motionDuration(240),easing:cubicOut});
  $effect(()=>{if(actionTrack) drawerTrack=actionTrack;});
  $effect(()=>{const target=actionTrack ? naturalHeight : 0;if(expansion.target!==target)expansion.target=target;});
  let drawerIndex = $derived(rows.findIndex(r=>r.kind==='track' && r.track.id===drawerTrack?.id));
  let extra = $derived(drawerIndex<0 ? 0 : expansion.current);
  let range = $derived(drawerWindow(Math.max(0, scroll - offset), height, rows.length, rowHeight,drawerIndex,extra));
  let rangeStart = $derived(range.start), rangeEnd = $derived(range.end), rangeTop = $derived(range.top);
  function toggleGroup(key: string) { const next = new Set(collapsed); next.has(key) ? next.delete(key) : next.add(key); collapsed = next; }
  let albums = $derived([...new Map(tracks.map(t => [`${t.artist}\0${t.album}`, t])).values()]);
  let focusIndex = $state(0);
  let focusRow = $derived(rows[focusIndex]);
  let spineWidth = $state(640);
  let spineColumns = $derived(Math.max(1, Math.floor((spineWidth - 203) / 80)));
  let spineRows = $derived(Math.ceil(albums.length / spineColumns));
  let spineDrawer = $derived(albums.findIndex(t=>t.id===drawerTrack?.id));
  let spineDrawerRow = $derived(spineDrawer<0 ? -1 : Math.floor(spineDrawer/spineColumns));
  let spineExtra = $derived(spineDrawerRow<0 ? 0 : expansion.current);
  let spineRange = $derived(drawerWindow(Math.max(0, scroll - offset), height, spineRows, 242,spineDrawerRow,spineExtra));
  let spineStart = $derived(spineRange.start), spineEnd = $derived(spineRange.end), spineTop = $derived(spineRange.top);
  function keyboard(e: KeyboardEvent) {
    if (e.ctrlKey || e.altKey || e.metaKey || e.target instanceof HTMLButtonElement) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault(); focusIndex = Math.max(0, Math.min(rows.length - 1, focusIndex + (e.key === 'ArrowDown' ? 1 : -1)));
      const top = offset + focusIndex * rowHeight + (focusIndex>drawerIndex && drawerIndex>=0 ? extra : 0);
      if (!viewport) return;
      const root = scrollRoot || viewport;
      if (top < root.scrollTop) root.scrollTop = top;
      else if (top + rowHeight > root.scrollTop + height) root.scrollTop = top + rowHeight - height;
    }
    if (e.key === 'Enter' && focusRow) { if (focusRow.kind === 'track') onplay(focusRow.track); else toggleGroup(focusRow.key); }
  }
  $effect(() => {
    const node = viewport, root = scrollRoot || node;
    if (!node || !root) return;
    const measure = () => {
      height = root.clientHeight || 500;
      spineWidth = node.clientWidth || 640;
      offset = root === node ? 0 : node.getBoundingClientRect().top - root.getBoundingClientRect().top + root.scrollTop - root.clientTop;
    };
    // Scroll events only record the offset; geometry reads force synchronous layout.
    const onscroll = () => { synced = root.scrollTop; scroll = synced; };
    const observer = new ResizeObserver(measure);
    observer.observe(root);
    if (root !== node) {
      observer.observe(node);
      const pane = node.parentElement;
      if (pane && pane !== root) observer.observe(pane);
      const stage = root.querySelector('.now-stage');
      if (stage) observer.observe(stage);
    }
    root.addEventListener('scroll', onscroll, { passive: true }); measure();
    synced = root.scrollTop;
    return () => { observer.disconnect(); root.removeEventListener('scroll', onscroll); };
  });
  $effect(() => { const root = scrollRoot || viewport; if (root && Math.abs(scroll - synced) > 1) { synced = scroll; root.scrollTop = scroll; } });
</script>
{#if !tracks.length}
  <div class="empty-state"><SearchX size={32} strokeWidth={1} /><h3>No tracks in this view</h3><p>Import audio or change filters.</p><button class="primary" onclick={onimport}><FolderPlus size={16} /> Import audio</button></div>
{:else if lens === 'spines'}
  <div class="spine-viewport" class:shared-scroll={!!scrollRoot} bind:this={viewport}>
    <div style:height={spineRows * 242 + spineExtra + 12+'px'} style:position="relative">
    <div style:position="absolute" style:inset="0 0 auto" style:top={spineTop + 12+'px'}>
    {#each Array.from({length:spineEnd-spineStart},(_,j)=>spineStart+j) as row (row)}
      <div class="spine-grid" style:height="242px" style:grid-template-columns={'repeat('+spineColumns+', 68px)'}>
      {#each albums.slice(row*spineColumns,(row+1)*spineColumns) as track,j (track.id)}
        {@const i = row*spineColumns+j}
        <button class="album-spine" style={`--spine:${['#9fbcac', '#c6b59b', '#9ba8bd', '#c78c64', '#b0b19b'][i % 5]}`} onclick={() => onplay(track)} oncontextmenu={e => oncontext(e, track)} draggable="true" ondragstart={e => drag(e,track)}>
          <span class="spine-cover"><Sleeve {track}/></span><span class="spine-number">{String(i + 1).padStart(2, '0')}</span><strong>{track.album}</strong><span>{track.artist}</span><Disc3 size={20} />
        </button>
      {/each}
      </div>
      {#if row===spineDrawerRow}{@render drawer()}{/if}
    {/each}
    </div></div>
  </div>
{:else}
  <div class="table-header" class:detailed={details}><span></span><span>#</span><span>Title <ArrowDown size={12} /></span><span class="artist-col">Artist</span><span class="album-col">Album</span><span class="duration-col">Time</span><span>Source</span><span></span></div>
  <div class="track-viewport" class:shared-scroll={!!scrollRoot} bind:this={viewport} role="grid" aria-label="Music library" aria-rowcount={rows.length} aria-activedescendant={focusRow ? 'row-'+encodeURIComponent(focusRow.key) : undefined} tabindex="0" onkeydown={keyboard}>
    <div class="track-spacer" style:height={`${rows.length * rowHeight + extra}px`}>
      <div class="track-window" style:transform={`translateY(${rangeTop}px)`}>
        {#each rows.slice(rangeStart, rangeEnd) as row, index (row.key)}
          {@const n = rangeStart + index}
          {#if row.kind === 'group'}
            <div role="row" id={'row-'+encodeURIComponent(row.key)} class="group-row" style:height={rowHeight+'px'} aria-rowindex={n+1}><button onclick={() => toggleGroup(row.key)} aria-expanded={!collapsed.has(row.key)}><span>{collapsed.has(row.key) ? '+' : '−'}</span><strong>{row.title}</strong><small>{collectionSummary(row.tracks)}</small></button></div>
          {:else}
          {@const track = row.track}
          <div id={'row-'+encodeURIComponent(track.id)} class="track-row" class:detailed={details} class:selected={selection.includes(track.id)} style:height={rowHeight+(n===drawerIndex ? extra : 0)+'px'} style:grid-template-rows={rowHeight+'px'+(n===drawerIndex ? ' auto' : '')} style:row-gap="0" class:current={active === track.id} class:keyboard-focus={n === focusIndex} role="row" tabindex="-1" aria-rowindex={n + 1} aria-selected={selection.includes(track.id) || active === track.id} oncontextmenu={e => oncontext(e, track)} draggable="true" ondragstart={e => drag(e,track)}>
            <button class="select-track" aria-label={'Select '+track.title} aria-pressed={selection.includes(track.id)} onclick={() => onselect(track.id)}><span class="check-box">{#if selection.includes(track.id)}<Check size={12} strokeWidth={3} />{/if}</span></button>
            <div class="track-index">{#if active === track.id}<span class="equal-bars"><i></i><i></i><i></i></span>{:else}<span>{String(row.index + 1).padStart(2, '0')}</span>{/if}</div>
            <button class="track-identity" onclick={() => onplay(track)} aria-label={`Play ${track.title} by ${track.artist}`}><Sleeve {track} /><span><strong>{track.title}</strong><small>{track.artist}</small>{#if details}<span class="track-technical">{track.codec} · {track.sample_rate/1000} kHz{track.bitrate ? ' · '+track.bitrate+' kbps' : ''}{track.file_size ? ' · '+formatBytes(track.file_size) : ''}{ratings[track.id] ? ' · '+ratings[track.id]+'★' : ''}</span>{/if}</span><Play size={13} class="row-play" /></button>
            <span class="artist-col">{track.artist}</span><span class="album-col truncate">{track.album}</span>
            <span class="duration-col mono">{formatTime(track.duration_ms)}</span><span class="format">{track.codec}</span>
            <div class="row-actions"><button class:liked={favorites.includes(track.id)} aria-label={`${favorites.includes(track.id) ? 'Unfavorite' : 'Favorite'} ${track.title}`} onclick={() => onfavorite(track.id)}><Heart size={14} fill={favorites.includes(track.id) ? 'currentColor' : 'none'} /></button><button aria-label={`Queue ${track.title}`} onclick={() => onqueue(track)}><Plus size={15} /></button></div>
            {#if n===drawerIndex}{@render drawer()}{/if}
          </div>
          {/if}
        {/each}
      </div>
    </div>
  </div>
{/if}





{#snippet drawer()}
  <div class="row-drawer" style:height={expansion.current+'px'} inert={!actionTrack} aria-hidden={!actionTrack}>
    <div bind:clientHeight={naturalHeight}>{#if actions && drawerTrack}{@render actions(drawerTrack)}{/if}</div>
  </div>
{/snippet}
<style>.row-drawer{overflow:hidden;overflow-anchor:none;grid-column:2/-1;grid-row:2;align-self:start}.row-drawer>div{display:flow-root}</style>
