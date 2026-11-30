<script lang="ts">
  import { onDestroy } from 'svelte';
  import { flip } from 'svelte/animate';
  import { cubicOut } from 'svelte/easing';
  import { motionDuration } from '../lib/motion';
  import GripVertical from '@lucide/svelte/icons/grip-vertical';
import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
import ArrowDownRight from '@lucide/svelte/icons/arrow-down-right';
import ListMusic from '@lucide/svelte/icons/list-music';
import X from '@lucide/svelte/icons/x';
  import Sleeve from './Sleeve.svelte';
  import { windowRange, queueKeys, type Track } from '../lib/model';
  let { tracks, current, onplay, onmove, onremove, onclose, expanded=true }: { tracks: Track[]; current: number; expanded?:boolean; onplay: (i: number) => void; onmove: (from: number, to: number) => void; onremove: (i: number) => void; onclose: () => void } = $props();
  let scroll = $state(0), height = $state(500), list = $state<HTMLDivElement>();
  let dragIndex = $state(-1), dropIndex = $state(-1);
  let upcoming=$derived(Math.max(0,tracks.length-current-1));
  let range = $derived(expanded?windowRange(scroll,height,upcoming,64):{start:0,end:Math.min(4,upcoming)});
  let keys=$derived(queueKeys(tracks));
  let scrolling = false, scrollTimer: ReturnType<typeof setTimeout>;
  function scrolled(e:Event) {scrolling=true;scroll=(e.currentTarget as HTMLElement).scrollTop;clearTimeout(scrollTimer);scrollTimer=setTimeout(()=>scrolling=false,150);}
  let cancelDrag=()=>{};
  function drag(e:PointerEvent,index:number) {
    if(e.button!==0 || !list)return;
    e.preventDefault(); cancelDrag();
    const grip=e.currentTarget as HTMLElement, root=list, start=e.clientY, initial=current, order=keys.join('\0');
    let y=start,moved=false,frame=0;
    grip.setPointerCapture(e.pointerId);dragIndex=index;dropIndex=index;
    const locate=()=>{
      const rect=root.getBoundingClientRect();
      dropIndex=Math.max(current+1,Math.min(tracks.length-1,current+1+Math.floor((y-rect.top+root.scrollTop)/64)));
    };
    const autoScroll=()=>{
      if(moved && expanded){const r=root.getBoundingClientRect();root.scrollTop+=y<r.top+32?-8:y>r.bottom-32?8:0;locate();}
      frame=requestAnimationFrame(autoScroll);
    };
    const move=(ev:PointerEvent)=>{if(ev.pointerId!==e.pointerId)return;y=ev.clientY;moved ||= Math.abs(y-start)>4;if(moved)locate();};
    const finish=(ev:PointerEvent)=>{if(ev.pointerId===e.pointerId)stop(ev.type==='pointerup');};
    const escape=(ev:KeyboardEvent)=>{if(ev.key==='Escape'){ev.preventDefault();ev.stopPropagation();stop(false);}};
    function stop(commit:boolean){
      const target=dropIndex;cancelAnimationFrame(frame);
      grip.removeEventListener('pointermove',move);grip.removeEventListener('pointerup',finish);grip.removeEventListener('pointercancel',finish);grip.removeEventListener('lostpointercapture',lost);
      window.removeEventListener('keydown',escape,true);
      if(grip.hasPointerCapture(e.pointerId))grip.releasePointerCapture(e.pointerId);
      dragIndex=-1;dropIndex=-1;cancelDrag=()=>{};
      if(commit && moved && current===initial && keys.join('\0')===order && target!==index)onmove(index,target);
    }
    const lost=()=>stop(false);
    cancelDrag=()=>stop(false);
    grip.addEventListener('pointermove',move);grip.addEventListener('pointerup',finish);grip.addEventListener('pointercancel',finish);grip.addEventListener('lostpointercapture',lost);
    window.addEventListener('keydown',escape,true);frame=requestAnimationFrame(autoScroll);
  }
  onDestroy(()=>{clearTimeout(scrollTimer);cancelDrag();});
</script>
<div class="queue-intro"><div><h2>Up next</h2><p>{tracks.length} tracks · Drag to reorder</p></div><button class="panel-close" aria-label={expanded?'Collapse queue':'Show full queue'} aria-expanded={expanded} onclick={onclose}>{#if expanded}<X size={20}/>{:else}<ListMusic size={20}/>{/if}</button></div>
<div class="queue-list" class:queue-preview={!expanded} role="list" aria-label="Playback queue" bind:this={list} bind:clientHeight={height} onscroll={scrolled}>
  {#if !upcoming}<p class="queue-empty">Drop tracks onto the queue button.</p>{/if}
  <div style:height={`${(expanded?upcoming:Math.min(4,upcoming)) * 64}px`} style:position="relative">
    <div style:position="absolute" style:inset="0 0 auto" style:transform={`translateY(${range.start * 64}px)`}>
      {#each tracks.slice(current+1+range.start, current+1+range.end) as track, j (keys[current+1+range.start+j])}
        {@const i = current+1+range.start+j}
        <div animate:flip={{duration:()=>scrolling?0:motionDuration(280),easing:cubicOut}} role="listitem" class="queue-item" class:dragging={dragIndex===i} class:drop-target={dropIndex===i && dragIndex!==i}>
          <button class="queue-grip" aria-label={'Drag '+track.title+' to reorder'} onpointerdown={e=>drag(e,i)}><GripVertical size={13}/></button><button class="queue-track" onclick={() => onplay(i)}><Sleeve {track} /><span><strong>{track.title}</strong><small>{track.artist}</small></span></button>
          <div class="queue-actions" inert={!expanded} class:queue-hint-hidden={!expanded}><button aria-label={`Move ${track.title} up`} disabled={i === current+1} onclick={() => onmove(i, i - 1)}><ArrowUpRight size={13} /></button><button aria-label={`Move ${track.title} down`} disabled={i === tracks.length - 1} onclick={() => onmove(i, i + 1)}><ArrowDownRight size={13} /></button><button aria-label={`Remove ${track.title} from queue`} onclick={() => onremove(i)}><X size={13} /></button></div>
        </div>
      {/each}
    </div>
  </div>
</div>




<style>.queue-hint-hidden{visibility:hidden}.queue-preview{overflow:hidden!important}.queue-grip{display:flex;align-items:center;touch-action:none;cursor:grab;min-width:24px;height:44px;color:#91a0b7}.dragging{opacity:.5}.drop-target{box-shadow:inset 0 2px var(--accent)}.queue-intro{flex:none}.queue-list{min-height:0}</style>
