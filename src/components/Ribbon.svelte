<script lang="ts">
  import { untrack } from 'svelte';
  import { blendWave, waveSamples, waveSegment } from '../lib/waveform';
  import { motionDuration } from '../lib/motion';
  import BookmarkPlus from '@lucide/svelte/icons/bookmark-plus';
  import Repeat2 from '@lucide/svelte/icons/repeat-2';
  import type { PhraseLoop } from '../lib/model';
  import { formatTime, type Track } from '../lib/model';
  let {trackId = "", loopAvailable = false, phrase = null, onloop = () => {}, wave, nextWave = [], incomingStart = 0, pending = false, preparing = false, position, duration, pins, onseek, onbookmark, native, next, names = {}, overlapSeconds = 12, overlapEnabled = true, oninspect = () => {} }: {trackId?:string;loopAvailable?:boolean;phrase?:PhraseLoop|null;onloop?:(range:{startMs:number;endMs:number}|null)=>void; wave: number[][]; nextWave?:number[][]; incomingStart?:number; pending?: boolean; preparing?: boolean; position: number; duration: number; pins: number[]; onseek: (n: number) => void; onbookmark: () => void; native: boolean; next?: Track; names?: Record<number,string>; overlapSeconds?: number; overlapEnabled?: boolean; oninspect?: () => void } = $props();
  let progress = $derived(duration ? Math.min(100, position / duration * 100) : 0);
  let timelineWidth=$state(0);
  let progressPx=$derived(progress/100*timelineWidth);
  let editing=$state(false), a=$state(0), b=$state(0);
  let drag=$state<{id:number;start:number;end:number}|null>(null);
  let active=$derived(phrase?.trackId===trackId ? phrase : null);
  let selection=$derived(drag ? {startMs:Math.min(drag.start,drag.end),endMs:Math.max(drag.start,drag.end)} : active);
  $effect(()=>{trackId;editing=false;drag=null;});
  function editLoop(){a=active?active.startMs/1000:Math.floor(position)/1000;b=active?active.endMs/1000:Math.min(duration,position+10000)/1000;editing=!editing;}
  function commitLoop(start:number,end:number){
    if(!Number.isFinite(start)||!Number.isFinite(end))return;
    const startMs=Math.max(0,Math.round(Math.min(start,end))),endMs=Math.min(duration,Math.round(Math.max(start,end)));
    if(endMs-startMs<100)return;
    onloop({startMs,endMs});editing=false;
  }
  function pointerTime(e:PointerEvent){const r=(e.currentTarget as HTMLInputElement).getBoundingClientRect();return Math.max(0,Math.min(duration,(e.clientX-r.left)/r.width*duration));}
  function loopDown(e:PointerEvent){if(e.button!==2 || !loopAvailable || !duration)return;e.preventDefault();(e.currentTarget as HTMLInputElement).setPointerCapture(e.pointerId);const at=pointerTime(e);drag={id:e.pointerId,start:at,end:at};}
  function loopMove(e:PointerEvent){if(drag?.id===e.pointerId){e.preventDefault();drag={...drag,end:pointerTime(e)};}}
  function loopUp(e:PointerEvent){if(drag?.id!==e.pointerId)return;e.preventDefault();const range=drag;drag=null;(e.currentTarget as HTMLInputElement).releasePointerCapture(e.pointerId);if(Math.abs(range.start-range.end)>=100)commitLoop(range.start,range.end);else if(active)onloop(null);else editLoop();}
  let handle=$state<'startMs'|'endMs'|null>(null);
  function adjustHandle(e:PointerEvent){if(!handle||!active)return;const r=(e.currentTarget as HTMLElement).parentElement!.getBoundingClientRect();const n=Math.max(0,Math.min(duration,(e.clientX-r.left)/r.width*duration));onloop({...active,[handle]:Math.round(handle==='startMs'?Math.min(n,active.endMs-100):Math.max(n,active.startMs+100))});}
  let previewOverlap = $derived(!!next && wave.length > 0 && !active);
  let overlapWidth=$derived(Math.min(350,Math.max(1,overlapSeconds*1000/Math.max(1,duration)*1000)));
  let previewing = $state(false);
  let displayed = $state.raw<number[][]>([]);
  $effect(() => {
    const target = waveSamples(wave);
    const from = untrack(() => displayed.length ? displayed : waveSamples([]));
    const duration = motionDuration(360);
    if (!duration) { displayed = target; return; }
    let frame = 0, started = performance.now();
    const step = (now: number) => {
      const at = Math.min(1, Math.max(0, (now-started)/duration));
      displayed = blendWave(from, target, 1-Math.pow(1-at,3));
      if (at < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  });
  let paths = $derived([0, 1, 2].map(band => displayed.map((p, i) => {
    const at = i / displayed.length, x = at * 1000;
    const fade = previewOverlap && overlapEnabled && at > 1-overlapWidth/1000 ? (1-at)/(overlapWidth/1000) : 1;
    const h = Math.max(.8, (p[band] || 0) * (band === 0 ? 29 : 24) * fade);
    return 'M'+x.toFixed(1)+','+(30-h).toFixed(1)+'v'+(h*2).toFixed(1);
  }).join('')));
  let incoming = $derived(waveSegment(nextWave,incomingStart*1000,(incomingStart+overlapSeconds)*1000,next?.duration_ms||0,69).map((p, i) => {
    const x = 1000-overlapWidth + i / 68 * overlapWidth, h = (.8 + (p[1] || 0) * 23) * i / 68;
    return 'M'+x.toFixed(1)+','+(30-h).toFixed(1)+'v'+(h*2).toFixed(1);
  }).join(''));
</script>
<div class="sonic-ribbon" style:--overlap-width={overlapWidth/10+'%'} class:previewing={previewOverlap && previewing} class:overlap-off={!overlapEnabled}>
  <div class="ribbon-annotation"><div>{#if loopAvailable && duration}<div class="phrase-actions"><button class:loop-active={!!active} aria-label={active?'Release phrase loop':'Set phrase loop'} aria-expanded={editing} title="Right-drag the waveform to loop a phrase" onclick={()=>active?onloop(null):commitLoop(Math.min(position,Math.max(0,duration-10000)),Math.min(duration,position+10000))}><Repeat2 size={12}/>{active ? formatTime(active.startMs)+' – '+formatTime(active.endMs)+' · release' : 'Loop'}</button>{#if active}<button aria-label="Edit phrase loop" onclick={editLoop}>Edit</button>{/if}</div>{/if}{#if previewOverlap}
    <div class="overlap-interaction" role="group" aria-label="Overlap preview" onpointerleave={() => previewing = false}>
      <button class="overlap-preview" aria-label={overlapEnabled ? 'Preview '+overlapSeconds+'-second overlap' : 'Inspect overlap (off)'} aria-expanded={previewing} onpointerenter={() => previewing = true} onfocus={() => previewing = true} onblur={() => previewing = false} onclick={oninspect} onkeydown={e => { if (e.key === 'Escape') { e.stopPropagation(); previewing = false; } }}><i></i><span aria-hidden={!previewing}>{overlapEnabled ? overlapSeconds+'s overlap' : 'Overlap off'} · inspect</span><i></i></button>
    </div>
  {/if}</div></div>
  <div class="phrase-editor" class:open={editing} inert={!editing}><div><form onsubmit={e=>{e.preventDefault();commitLoop(a*1000,b*1000);}}>
    <span>Loop a phrase</span><label>A <input aria-label="Loop start in seconds" type="number" min="0" max={duration/1000} step="0.001" bind:value={a}/><small>s</small></label><label>B <input aria-label="Loop end in seconds" type="number" min="0" max={duration/1000} step="0.001" bind:value={b}/><small>s</small></label><button type="submit" disabled={!Number.isFinite(a)||!Number.isFinite(b)||Math.abs(b-a)<.1}>Loop</button><button type="button" onclick={()=>editing=false}>Cancel</button><small>Free timing · right-drag to select</small>
  </form></div></div>
  <div class="ribbon-wave-row">
  <time class="ribbon-time">{formatTime(position)}</time>
  <div class="ribbon-timeline" bind:clientWidth={timelineWidth}>
    {#if displayed.length}
      <svg class="waveform" class:pending viewBox="0 0 1000 60" preserveAspectRatio="none" aria-hidden="true">
        {#if previewOverlap}<defs><linearGradient id="overlap-blend"><stop stop-color="var(--accent)"/><stop offset="1" stop-color="#36c9ec"/></linearGradient></defs><rect class="overlap-wash" x={1000-overlapWidth} y="4" width={overlapWidth} height="52" rx="4" fill="url(#overlap-blend)"/>{/if}
        {#each paths as d, i}<path {d} stroke={['var(--accent)','#54bad3','#e5dad2'][i]} stroke-width={i === 0 ? 1.6 : 1} opacity={i === 0 ? .8 : .65}/>{/each}
        {#if previewOverlap && overlapEnabled}<path d={incoming} stroke="#36c9ec" stroke-width="1.6" opacity=".9"/>{/if}
      </svg>
    {:else}<span class="wave-empty">{duration ? 'Analyzing the waveform…' : 'Choose a record to begin'}</span>{/if}
    {#if pending || preparing}<span class="wave-loading" class:audio-wait={preparing}>{preparing ? 'Preparing audio…' : 'Preparing waveform…'}</span>{/if}
    <div class="ribbon-shade"><div class="ribbon-future" style:transform={`translateX(${progressPx}px)`}></div></div>
    <div class="playhead" style:transform={`translateX(${progressPx}px)`}><i></i></div>
    {#if selection}<div class="phrase-range" style:left={selection.startMs/Math.max(1,duration)*100+'%'} style:width={(selection.endMs-selection.startMs)/Math.max(1,duration)*100+'%'} aria-hidden="true"><span>A</span><span>B</span></div>{/if}
    {#if active}{#each ['startMs','endMs'] as edge}{@const key=edge as 'startMs'|'endMs'}<button class="loop-handle" style:left={active[key]/duration*100+'%'} aria-label={key==='startMs'?'Loop A':'Loop B'} title="Drag to adjust loop" onpointerdown={e=>{if(e.button!==0)return;handle=key;e.currentTarget.setPointerCapture(e.pointerId);e.preventDefault();}} onpointermove={adjustHandle} onpointerup={()=>handle=null} onpointercancel={()=>handle=null} onkeydown={e=>{if(e.key==='ArrowLeft'||e.key==='ArrowRight'){e.preventDefault();const n=active![key]+(e.key==='ArrowRight'?100:-100);commitLoop(key==='startMs'?Math.min(n,active!.endMs-100):active!.startMs,key==='endMs'?Math.max(n,active!.startMs+100):active!.endMs);}}}>{key==='startMs'?'A':'B'}</button>{/each}{/if}
    {#each pins as pin}<button class="bookmark-pin" style:left={Math.min(100,pin/Math.max(1,duration)*100)+'%'} onclick={() => onseek(pin)} aria-label={'Seek to '+(names[pin] || 'bookmark')+' at '+formatTime(pin)} title={(names[pin] ? names[pin]+' · ' : '')+formatTime(pin)}></button>{/each}
    <input type="range" class="ribbon-seek" aria-label="Playback position" min="0" max={Math.max(1,duration)} step="100" value={position} disabled={!duration} oninput={e => {if(!drag)onseek(Number(e.currentTarget.value));}} onpointerdown={loopDown} onpointermove={loopMove} onpointerup={loopUp} onpointercancel={()=>drag=null} oncontextmenu={e=>e.preventDefault()}/>
  </div>
  <time class="ribbon-time">{formatTime(duration)}</time>
  <button class="bookmark-control" onclick={onbookmark} disabled={!duration} title="Add bookmark (B)" aria-label="Add beat bookmark"><BookmarkPlus size={18}/></button>
  </div>
</div>

<style>.wave-loading{position:absolute;top:0;left:12px;font-size:10px;color:#a6b3c4;pointer-events:none}.audio-wait{animation:audio-wait 180ms 300ms both}@keyframes audio-wait{from{opacity:0}to{opacity:1}}.waveform{transition:opacity 240ms}.waveform.pending{opacity:.24}
.phrase-actions{position:absolute;left:0;top:2px;display:flex;gap:8px}.phrase-actions button{font-size:10px;color:#99a9bb;display:flex;align-items:center;gap:5px;min-height:22px}.phrase-actions button:hover,.phrase-actions .loop-active{color:var(--accent)}.phrase-range{position:absolute;inset-block:5px;background:rgb(var(--accent-rgb,255 183 197) / 0.06667);border-inline:2px solid var(--accent);pointer-events:none;z-index:0}.phrase-range span{position:absolute;top:0;font-size:9px;color:var(--accent)}.phrase-range span:first-child{left:4px}.phrase-range span:last-child{right:4px}.phrase-editor{display:grid;grid-template-rows:0fr;transition:grid-template-rows 260ms cubic-bezier(.2,.8,.2,1);min-width:0}.phrase-editor.open{grid-template-rows:1fr}.phrase-editor>div{overflow:hidden}.phrase-editor form{display:flex;align-items:center;gap:12px;padding:6px 0 10px;flex-wrap:wrap;color:#9caabd;font-size:11px}.phrase-editor label{display:flex;align-items:center;gap:5px}.phrase-editor input{width:80px;border:1px solid #ffffff1b;border-radius:7px;padding:5px 7px;background:#1a2028;color:#ffe9ef;font:inherit}.phrase-editor button{padding:6px 10px;border-radius:8px;background:rgb(var(--accent-rgb,255 183 197) / 0.06667);color:var(--accent)}.phrase-editor button:disabled{opacity:.3}.phrase-editor small{font-size:10px;color:#728599}@media(prefers-reduced-motion:reduce){.phrase-editor{transition:none}}
.loop-handle{position:absolute;z-index:4;top:0;bottom:0;width:24px;transform:translateX(-50%);touch-action:none;cursor:ew-resize;color:var(--accent);font-size:10px;background:linear-gradient(90deg,transparent 45%,var(--accent) 45% 55%,transparent 55%);align-items:flex-start;padding-top:1px;text-shadow:0 1px 4px #000}.loop-handle:active{transform:translateX(-50%)}
</style>
