<script lang="ts">
  import Play from '@lucide/svelte/icons/play';
  import Pause from '@lucide/svelte/icons/pause';
  import SkipBack from '@lucide/svelte/icons/skip-back';
  import SkipForward from '@lucide/svelte/icons/skip-forward';
  import Maximize2 from '@lucide/svelte/icons/maximize-2';
  import {getCurrentWindow} from '@tauri-apps/api/window';
  import {native} from '../lib/client';
  import {activeLine,type Lyrics} from '../lib/lyrics';
  import type {Workspace} from '../lib/workspace.svelte';
  let {w,lyrics,wave,onexit,onexpand}:{w:Workspace;lyrics:Lyrics;wave:number[][];onexit:()=>void;onexpand:(expanded:boolean)=>void}=$props();
  let expanded=$state(false),leaving:ReturnType<typeof setTimeout>|undefined;
  let line=$derived(lyrics.lines[Math.max(0,activeLine(lyrics.lines,w.position))]?.text||'No lyrics available.');
  let progress=$derived(Math.max(0,Math.min(100,w.position/Math.max(1,w.playback.duration_ms)*100)));
  let paths=$derived([0,1,2].map(b=>Array.from({length:120},(_,i)=>{const p=wave[Math.floor(i/120*wave.length)];const h=Math.max(.6,(p?.[b]||0)*(b===0?13:10));return `M${i/119*400},${15-h}v${h*2}`;}).join('')));
  function show(){clearTimeout(leaving);if(!expanded){expanded=true;onexpand(true);}}
  function hide(){clearTimeout(leaving);leaving=setTimeout(()=>{expanded=false;onexpand(false);},450);}
  async function drag(e:MouseEvent){if(e.button!==0)return;if(native){e.preventDefault();try{await getCurrentWindow().startDragging();}catch(error){w.notify('Cannot move compact player: '+error);}}}
  $effect(()=>()=>clearTimeout(leaving));
</script>
<section class="compact-player" class:expanded aria-label="Compact player" onpointerenter={show} onpointerleave={hide} onfocusin={show} onfocusout={e=>{if(!e.currentTarget.contains(e.relatedTarget as Node))hide();}}>
  <div class="compact-heading"><button class="compact-drag" aria-label="Drag compact player" onmousedown={drag}><strong>{w.selected?.title||'Tracksy'}</strong><span>{w.selected?.artist||'Select a track'}</span></button><button class="compact-exit" aria-label="Return to full player" title="Return to full player (Esc)" onclick={onexit}><Maximize2 size={16}/></button></div>
  <div class="compact-progress"><svg viewBox="0 0 400 30" preserveAspectRatio="none" aria-hidden="true">{#each paths as d,i}<path {d} stroke={['#ffb7c5','#54bad3','#e5dad2'][i]}/>{/each}</svg><i style:left={progress+'%'}></i><input aria-label="Compact playback position" type="range" min="0" max={Math.max(1,w.playback.duration_ms)} step="100" value={w.position} disabled={!w.selected} oninput={e=>w.control('seek',+e.currentTarget.value)}/></div>
  <div class="compact-details" inert={!expanded}><p>{line}</p><div><button aria-label="Previous track" disabled={!w.selected} onclick={()=>w.control('previous')}><SkipBack size={19}/></button><button class="compact-play" aria-label={w.playback.status==='Playing'?'Pause':'Play'} disabled={!w.selected} onclick={()=>w.control('toggle')}>{#if w.playback.status==='Playing'}<Pause size={21} fill="currentColor"/>{:else}<Play size={21} fill="currentColor"/>{/if}</button><button aria-label="Next track" disabled={!w.selected} onclick={()=>w.control('next')}><SkipForward size={19}/></button></div></div>
</section>
<style>
.compact-player{height:100dvh;max-width:460px;margin:auto;overflow:hidden;box-sizing:border-box;padding:10px 16px;background:#11151b;color:#f4e6e9}.compact-heading{display:flex;align-items:center;gap:12px}.compact-drag{display:block;min-width:0;flex:1;text-align:left;cursor:grab;padding:0}.compact-drag strong,.compact-drag span{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.compact-drag strong{font-size:13px;font-weight:550;line-height:19px}.compact-drag span{font-size:10px;color:#8c9aaf;line-height:14px}.compact-exit{color:#9ca9bc;padding:7px;border-radius:10px}.compact-progress{position:relative;height:24px;margin-top:3px}.compact-progress svg{width:100%;height:24px;fill:none;opacity:.55;transition:opacity .25s}.compact-progress i{position:absolute;top:1px;bottom:1px;background:#ffd9e5;width:1px;pointer-events:none}.compact-progress input{position:absolute;inset:0;width:100%;opacity:0;cursor:pointer}.compact-progress:focus-within{outline:1px solid var(--accent);border-radius:4px}.compact-details{opacity:0;transform:translateY(8px);transition:opacity .22s,transform .28s}.expanded .compact-details{opacity:1;transform:translateY(0)}.compact-details p{font-size:12px;color:#cbb9c1;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;text-align:center;margin:6px 0 4px}.compact-details>div{display:flex;justify-content:center;align-items:center;gap:24px}.compact-details button{padding:6px;color:#b2adbb}.compact-details .compact-play{color:var(--accent)}.compact-exit:hover{color:var(--accent);background:rgb(var(--accent-rgb,255 183 197) / 0.06275)}@media(min-width:600px){.compact-player{height:164px;margin:10vh auto;border:1px solid #ffffff20;border-radius:15px;box-shadow:0 20px 80px #0008}}
</style>
