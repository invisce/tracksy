<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Settings from '@lucide/svelte/icons/settings';
  import Search from '@lucide/svelte/icons/search';
import LibraryIcon from '@lucide/svelte/icons/library';
import Heart from '@lucide/svelte/icons/heart';
import Folder from '@lucide/svelte/icons/folder';
import Plus from '@lucide/svelte/icons/plus';
import Disc3 from '@lucide/svelte/icons/disc-3';
import ListMusic from '@lucide/svelte/icons/list-music';
import Minimize2 from '@lucide/svelte/icons/minimize-2';
import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
import Volume2 from '@lucide/svelte/icons/volume-2';
import Shuffle from '@lucide/svelte/icons/shuffle';
import SkipBack from '@lucide/svelte/icons/skip-back';
import SkipForward from '@lucide/svelte/icons/skip-forward';
import Play from '@lucide/svelte/icons/play';
import Pause from '@lucide/svelte/icons/pause';
import Repeat2 from '@lucide/svelte/icons/repeat-2';
import Maximize2 from '@lucide/svelte/icons/maximize-2';
import Minus from '@lucide/svelte/icons/minus';
import X from '@lucide/svelte/icons/x';
import Check from '@lucide/svelte/icons/check';
import PanelLeftClose from '@lucide/svelte/icons/panel-left-close';
import PanelLeftOpen from '@lucide/svelte/icons/panel-left-open';
import Keyboard from '@lucide/svelte/icons/keyboard';
import CornerUpRight from '@lucide/svelte/icons/corner-up-right';
import Pencil from '@lucide/svelte/icons/pencil';
  import Workbench from './components/Workbench.svelte';
  import CompactPlayer from './components/CompactPlayer.svelte';
  import Library from './components/Library.svelte';
  import CrateDropShelf from './components/CrateDropShelf.svelte';
  import Sleeve from './components/Sleeve.svelte';
  import Ribbon from './components/Ribbon.svelte';
  import SearchDrawer from './components/SearchDrawer.svelte';
  import Statistics from './components/Statistics.svelte';
  import AppearanceSettings from './components/AppearanceSettings.svelte';
  import {applyAppearance, applyAdaptiveTheme} from './lib/appearance';
  import Shortcuts from './components/Shortcuts.svelte';
  import {Fullscreen} from './lib/fullscreen';
  import {shortcutAction,editsKeyboard} from './lib/shortcuts';
  import LyricsStage from './components/LyricsStage.svelte';
  import LyricsDetails from './components/LyricsDetails.svelte';
  import BassAura from './components/BassAura.svelte';
  import { loadLyrics } from './lib/lyrics-client';
  import type { Lyrics } from './lib/lyrics';
  import QueueView from './components/Queue.svelte';
  import { morph } from './lib/motion';
  import { finishBoot } from './lib/boot';
  import { measureWorkspace } from './lib/diagnostics';
  import { panelFocus } from './lib/focus';
  import { searchEntries } from './lib/search';
  import { Workspace } from './lib/workspace.svelte';
  import { filterTracks, formatTime, moveQueue, crateTracks, collectionSummary, type Layout, type Track } from './lib/model';
  import { native, subscribe, getWave, getTrackContext, compactWindow, fullscreenWindow, pocketLyrics, historyFlush, type WaveReady } from './lib/client';
  import { WaveCache } from './lib/waveform';
  import { neutralPalette, normalizePalette, previewPalette, cssColor, type Palette } from './lib/palette';
  import { demoWave } from './lib/demo';

  const w = new Workspace();
  $effect(()=>{if(w.ready)return applyAppearance(w.session.appearance);});
  $effect(()=>{if(w.ready && w.session.appearance.accent==='adaptive')applyAdaptiveTheme(paletteColors,w.playback.volume,themeBass,w.session.appearance.glow);});
  const screenMode=new Fullscreen(fullscreenWindow);
  const fullscreenError=(e:unknown)=>w.notify('Fullscreen: '+e);
  let compact=$state(false);
  let windowBusy=$state(0);
  let compactTransition=Promise.resolve();
  async function setCompact(enabled:boolean){
    windowBusy++;
    try{await (compactTransition=compactTransition.catch(()=>{}).then(async()=>{if(enabled&&native)await screenMode.stage(false);await compactWindow(enabled,false);}).then(()=>{}));compact=enabled;}
    catch(e){w.notify('Compact player: '+e);}
    finally{windowBusy--;}
  }
  function expandCompact(expanded:boolean){compactTransition=compactTransition.catch(()=>{}).then(()=>compactWindow(true,expanded)).then(()=>{});compactTransition.catch(e=>w.notify('Compact player: '+e));}
  let palette = $state(false); let paletteTrigger: HTMLElement | null = null;
  let searchQuery = $state(''), searchSelected = $state(0);
  let searchInput = $state<HTMLInputElement>(), searchButton = $state<HTMLButtonElement>();
  let matches = $derived(searchEntries(w.tracks, searchQuery));
  let lyricsButton = $state<HTMLButtonElement>();
  let lyricsMode = $derived(w.session.layout === 'lyrics');
  let immersive = $derived(lyricsMode || w.session.layout === 'theater');
  $effect(()=>{if(native&&w.ready)void screenMode.stage(immersive&&!compact&&!windowBusy).catch(fullscreenError);});
  async function toggleFullscreen(){await compactTransition.catch(()=>{});if(compact){await setCompact(false);if(compact)return;}await screenMode.toggle().catch(fullscreenError);}
  function fullscreenTitlebar(node:HTMLElement){
    const down=(e:MouseEvent)=>{if(e.target===node&&e.button===0&&e.detail===2){e.preventDefault();e.stopPropagation();void toggleFullscreen();}};
    node.addEventListener('mousedown',down);
    return {destroy:()=>node.removeEventListener('mousedown',down)};
  }
  let idle = $state(false); let idleTimer: ReturnType<typeof setTimeout>;
  let queueOpen = $state(false); let filters = $state(false); let info = $state('');
  let context = $state<{ track: Track } | null>(null);
  let tools = $state<''|'crates'|'bookmarks'|'metadata'|'studio'|'overlap'>('');
  let canvas = $state<HTMLElement>(), canvasHeight = $state(500);
  let sharedScroll = $derived(!immersive && !info && !tools);
  let toolIds = $state<string[]>([]), selection = $state<string[]>([]);
  let activeCrate = $derived(w.session.playlists.find(c => c.id === w.session.activeCrate));
  let wave = $state.raw<number[][]>([]);
  let wavePending = $state(false);
  let waveKey = '';
  let nextWave=$state.raw<number[][]>([]),nextWaveKey='';
  const waveCache = new WaveCache();
  function acceptWave(result: WaveReady) {
    waveCache.put(result);
    if(result.id===nextTrack?.id && result.key===nextWaveKey)nextWave=result.peaks||[];
    if (result.id !== w.selected?.id || result.key !== waveKey) return;
    wavePending = false;
    wave = result.peaks || [];
    if (result.error) w.notify('Waveform unavailable: '+result.error);
  }
  let dragging = $state(false);
  let crateDrag=$state<string[]>([]);
  function clearCrateDrag(){crateDrag=[];dragging=false;}
  function startCrateDrag(_e:DragEvent,track:Track){crateDrag=[track.id,...(selection.includes(track.id)?selection.filter(id=>id!==track.id&&w.byId.has(id)):[])];}
  function saveDragged(crate:string,ids:string[]){if(crate)w.saveToCrate(crate,ids);else w.crate(ids);}
  let visible = $derived(filterTracks(crateTracks(w.tracks, activeCrate, w.session), w.session.source, w.session.search, w.session.favorites, w.session.crate));
  let sourceName = $derived(activeCrate?.name || ({ all: 'The collection', local: 'Local collection', favorites: 'Your favorites', crate: 'Saved tracks' } as Record<string, string>)[w.session.source] || 'The collection');
  let queueTracks = $derived(w.queue.map(id => w.byId.get(id)).filter((t): t is Track => !!t));
  let nextTrack = $derived(queueTracks[w.current + 1]);
  let activePins = $derived(w.selected ? w.session.bookmarks[w.selected.id] || [] : []);
  let lyricData=$state.raw<Lyrics>({status:'missing',lines:[]}),lyricsRetry=$state(0);
  let bassEnergy=$state(0);
  let paletteColors=$state.raw<Palette>(neutralPalette);
  let bass=$derived(native?bassEnergy:(demoWave[Math.floor(w.position/40)%demoWave.length]?.[0] || 0)*.65);
  // Quantized so the adaptive theme's full-window CSS repaint runs a few times a second, not at 60 fps.
  let themeBass=$derived(Math.round(bass*20)/20);
  let frame=0;
  const animate=(now:number)=>{frame=0;w.tick(now);if(w.playback.status==='Playing')frame=requestAnimationFrame(animate);};
  $effect(()=>{if(w.playback.status==='Playing' && !frame)frame=requestAnimationFrame(animate);});

  function activity() { idle = false; clearTimeout(idleTimer); idleTimer = setTimeout(() => idle = true, 3500); }
  function layout(value: Layout) {
    morph(() => {
      const leavingLyrics = lyricsMode;
      tools = ''; info = ''; context = null; w.session.layout = value; queueOpen = false;
      if (value === 'lyrics' || value === 'theater') { palette = false; }
      w.persist(); activity();
      if (value === 'lyrics' || leavingLyrics) tick().then(() => lyricsButton?.focus());
    });
  }
  function source(value: string) { morph(() => { if(value==='crate'&&!w.session.playlists.some(p=>p.id==='saved-tracks'))w.session.playlists.push({id:'saved-tracks',name:'Saved tracks',ids:[]}); info = ''; context = null; if (palette) closePalette(); w.session.source = value==='crate'?'all':value; w.session.activeCrate = value==='crate'?'saved-tracks':''; selection = []; tools = ''; w.session.scroll = 0; w.persist(); }); }
  function openPalette() { morph(() => { if (immersive) layout('studio'); paletteTrigger = document.activeElement as HTMLElement; palette = true; tick().then(() => searchInput?.focus()); }); }
  function closePalette() { morph(() => { palette = false; tick().then(() => { if (paletteTrigger?.isConnected && paletteTrigger !== document.body) paletteTrigger.focus(); else searchButton?.focus(); }); }); }
  function openStatistics() { morph(() => { tools = ''; palette = false; context = null; queueOpen = false; info = 'stats'; }); }
  function toggleRail(){w.session.railCollapsed=!w.session.railCollapsed;w.persist();}
  async function openShortcuts(){
    if(compact){await setCompact(false);if(compact)return;}
    morph(()=>{if(immersive)layout('studio');tools='';palette=false;context=null;queueOpen=false;info='shortcuts';});
  }
  function queueAnchor(node:HTMLElement,open=false){
    const root=node.closest('.music-canvas') as HTMLElement;
    let baseLift=0;
    const apply=()=>node.style.setProperty('--queue-lift',(baseLift-root.scrollTop)+'px');
    const measure=()=>{const area=root.getBoundingClientRect();baseLift=node.getBoundingClientRect().top-area.top+root.scrollTop;node.style.setProperty('--queue-height',area.height+'px');apply();};
    // Geometry is only read on layout changes; scrolling only shifts the already-known offset.
    const observer=new ResizeObserver(measure);observer.observe(node);observer.observe(root);
    const stage=root.querySelector('.now-stage');if(stage)observer.observe(stage);
    const onscroll=()=>{if(open)apply();};
    root.addEventListener('scroll',onscroll,{passive:true});measure();
    return {update(value:boolean){open=value;if(open)apply();},destroy(){observer.disconnect();root.removeEventListener('scroll',onscroll);}};
  }
  function showQueue() { if(immersive)layout('studio'); tools='';info='';context=null;queueOpen=true; }
  function openTools(view: Exclude<typeof tools,''>, ids: string[] = []) { morph(() => {
    if (immersive) layout('studio'); queueOpen = false; info = ''; context = null; tools = view;
    toolIds = ids.length ? [...ids] : w.selected ? [w.selected.id] : [];
  }); }
  function selectCrate(id: string) { morph(() => { info = ''; context = null; tools = ''; selection = []; w.session.activeCrate = id; w.session.source = 'all'; w.session.scroll = 0; w.persist(); }); }
  function createCrate() { morph(() => { w.createCrate(selection); selection = []; openTools('crates'); }); }
  function toggleSelection(id: string) { selection = selection.includes(id) ? selection.filter(i => i !== id) : [...selection,id]; }
  function closeQueue() { queueOpen = false; }
  function contextMenu(e: MouseEvent, track: Track) { e.preventDefault(); (e.currentTarget as HTMLElement).focus({preventScroll:true}); context = { track }; }
  function selectSearch(index: number) {
    const item = matches[index]; if (!item) return;
    morph(() => {
      if (item.track) { info = ''; w.play(item.track, w.tracks); } else paletteAction(item.id);
      closePalette();
    });
  }
  function searchKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closePalette(); }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault(); searchSelected = Math.max(0, Math.min(matches.length - 1, searchSelected + (e.key === 'ArrowDown' ? 1 : -1)));
      tick().then(() => document.getElementById('command-'+searchSelected)?.scrollIntoView({ block: 'nearest' }));
    }
    if (e.key === 'Enter') { e.preventDefault(); selectSearch(searchSelected); }
  }
  function keydown(e: KeyboardEvent) {
    activity();
    if(e.defaultPrevented||e.isComposing||e.repeat||!w.ready)return;
    if(e.key==='Escape'&&crateDrag.length){e.preventDefault();clearCrateDrag();return;}
    const action=shortcutAction(e),typing=editsKeyboard(e.target);
    if(action==='fullscreen'){e.preventDefault();void toggleFullscreen();return;}
    if (action==='search') { e.preventDefault(); if(compact){void setCompact(false).then(()=>{if(!compact)openPalette();});}else{palette ? closePalette() : openPalette();} return; }
    if (e.key === 'Escape') { if(compact)void setCompact(false);else if (palette) closePalette(); else if (tools) morph(() => tools = ''); else if (context) context = null; else if (queueOpen) closeQueue(); else if (info) morph(() => info = ''); else if (immersive) layout('studio'); else void screenMode.exit().catch(fullscreenError); return; }
    if (palette || typing) return;
    if(!action)return;
    e.preventDefault();
    if(['toggle','stop','next','previous'].includes(action))void w.control(action);
    else if(action==='seek-back'||action==='seek-forward')void w.control('seek',Math.floor(Math.max(0,Math.min(w.playback.duration_ms,w.position+(action==='seek-forward'?5000:-5000)))));
    else if(action==='volume-up'||action==='volume-down')void w.control('volume',Math.max(0,Math.min(1,Math.round((w.playback.volume+(action==='volume-up' ? 0.05 : -0.05))*100)/100)));
    else if(action==='bookmark')w.bookmark();
    else if(action==='sidebar')toggleRail();
    else if(action==='shortcuts')void openShortcuts();
    else if(!compact)layout(action==='collection'?'crate':action==='lyrics'&&lyricsMode?'studio':action as Layout);
  }
  function resize(e: PointerEvent) {
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    const start = e.clientX, width = w.session.paneWidth;
    const move = (ev: PointerEvent) => { w.session.paneWidth = Math.max(280, Math.min(Math.min(560, innerWidth * .42), width + start - ev.clientX)); };
    const stop = () => { target.removeEventListener('pointermove', move); target.removeEventListener('pointerup', stop); target.removeEventListener('pointercancel', stop); w.persist(); };
    target.addEventListener('pointermove', move); target.addEventListener('pointerup', stop); target.addEventListener('pointercancel', stop);
  }
  function resizeKey(e: KeyboardEvent) { if(e.ctrlKey||e.altKey||e.metaKey)return; if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') { e.preventDefault(); w.session.paneWidth = Math.max(280, Math.min(Math.min(560, innerWidth * .42), w.session.paneWidth + (e.key === 'ArrowLeft' ? 20 : -20))); w.persist(); } }
  async function windowAction(action: 'minimize' | 'close') {
    if (!native) { w.notify('Window controls are available in the desktop app'); return; }
    try{
      if(action==='minimize')await screenMode.exit();
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow()[action]();
    }catch(error){w.notify('Window: '+error);}
  }
  async function removeQueue(i: number) {
    const next = w.queue.filter((_, j) => j !== i);
    const current = i < w.current ? w.current - 1 : Math.min(w.current, next.length - 1);
    if(i !== w.current) await w.editQueue(next,Math.max(0,current));
    else await w.replaceQueue(next, Math.max(0, current), 0, w.playback.status === 'Playing' && next.length > 0);
  }
  async function reorderQueue(from: number, to: number) {
    if (from === to || from<0 || to<0 || from>=w.queue.length || to>=w.queue.length) return;
    const current=from===w.current?to:from<w.current&&to>=w.current?w.current-1:from>w.current&&to<=w.current?w.current+1:w.current;
    await w.editQueue(moveQueue(w.queue,from,to), current);
  }
  function paletteAction(action: string) {
    if(action==='import-folder')void w.import(true);
    if(action==='shortcuts')void openShortcuts();
    if (action === 'tools-studio') openTools('studio');
    if (action === 'tools-bookmarks') openTools('bookmarks');
    if (action === 'tools-metadata') openTools('metadata');
    if (['studio', 'crate', 'theater', 'lyrics'].includes(action)) layout(action as Layout);
    if (action === 'import') w.import();
    if (action === 'filter') { source('local'); w.session.search = 'flac'; w.persist(); }
    if (action === 'favorites') source('favorites');
    if (action === 'queue') showQueue();
    if (action === 'stats') openStatistics();
  }
  async function dropTrack(e: DragEvent) { e.preventDefault(); dragging = false; const id = e.dataTransfer?.getData('tracksy/track'); const track = w.tracks.find(t => t.id === id); if (track) await w.enqueue(track); }
  $effect(() => {
    const track = w.selected; let canceled = false; waveKey = '';
    if (!track) { wave=[];wavePending=false; }
    else if (!native) {
      const offset=track.id.split('').reduce((n,c)=>n+c.charCodeAt(0),0)%demoWave.length;
      wave=demoWave.map((_,i)=>demoWave[(i+offset)%demoWave.length]);
    } else {
      const cached=waveCache.get(track.id);
      if(cached?.peaks)wave=cached.peaks;
      wavePending=true;
      getWave(track.id).then(result=>{
        if(canceled)return;
        waveKey=result.key;
        if(result.peaks) acceptWave({...result,error:null});
        else {
          const cached=waveCache.get(track.id);
          if(cached?.key===result.key)acceptWave(cached);
        }
      }).catch(e=>{if(!canceled){wavePending=false;wave=[];w.notify('Waveform unavailable: '+e);}});
    }
    return () => { canceled = true; };
  });
  $effect(() => { if (w.ready) { void w.session.scroll; w.persist(); } });
  $effect(()=>{
    const track=nextTrack;let canceled=false;nextWaveKey='';nextWave=[];
    if(track){
      if(!native)nextWave=demoWave;
      else getWave(track.id).then(result=>{if(canceled)return;nextWaveKey=result.key;if(result.peaks){waveCache.put({...result,error:null});nextWave=result.peaks;}else{const cached=waveCache.get(track.id);if(cached?.key===result.key)nextWave=cached.peaks||[];}}).catch(()=>{});
    }
    return()=>{canceled=true;};
  });
  $effect(()=>{
    const id=w.selected?.id||'',data=lyricData;
    if(native && data.status!=='loading')void pocketLyrics(id,data.status==='plain'?(data.plain||'').split('\n').map(text=>({at_ms:null,text})):data.lines.map(line=>({at_ms:line.start,text:line.text}))).catch(()=>{});
  });
  $effect(()=>{
    const track=w.selected;void lyricsRetry;
    const controller=new AbortController();
    lyricData={status:track?'loading':'missing',lines:[],message:track?undefined:'Select a track.'};
    if(track) {
      if(!native)paletteColors=previewPalette(track.sleeve || 0);
      const context=native?getTrackContext(track.id).catch(()=>null):Promise.resolve(null);
      context.then(data=>{
        controller.signal.throwIfAborted();
        if(native)paletteColors=normalizePalette(data?.palette);
        return loadLyrics(track,controller.signal,data?.lyrics);
      }).then(result=>{if(!controller.signal.aborted)lyricData=result;}).catch(error=>{
      if(!controller.signal.aborted)lyricData={status:'error',lines:[],message:error instanceof Error && error.message.startsWith('Lyrics')?error.message:'Connect to the internet to find lyrics, then try again.'};
    });
    } else paletteColors=neutralPalette;
    return ()=>controller.abort();
  });
  onMount(() => {
    let destroyed = false,closing=false; let unsubscribe = () => {}; let unclose = () => {}; let unmeasure = () => {};
    activity();
    (async () => {
      if (native && !destroyed) {
        try {
          const stop = await subscribe(p => { if(p.track_id !== (w.selected?.id ?? null))return; w.phraseLoop=p.phrase_loop; const age=Math.max(0,Math.min(100,Date.now()-p.system_time_ms));w.clock({...p,position_ms:Math.min(p.duration_ms,p.position_ms+(p.status==='Playing' && p.advancing?age:0))},p.event_type==='heartbeat',p.advancing); if(p.event_type==='transport')w.persist(); }, q => {
            w.queue = q.tracks.map(t => t.id); w.current = q.current_index;
            w.session.shuffle = q.is_shuffled; w.session.repeat = q.repeat_mode; w.persist();
          }, e => w.notify(e), value=>{bassEnergy=value.available && Number.isFinite(value.energy)?Math.max(0,Math.min(1,value.energy)):0;}, acceptWave, sound=>{w.session.processing=sound.processing;w.session.mix=sound.mix;w.persist();if(sound.name)w.notify('Sound · '+sound.name);});
          if (destroyed) stop(); else unsubscribe = stop;
        } catch(e) { w.notify('Playback updates unavailable: '+e); }
      }
      await w.init();
      if (destroyed) return;
      await tick();
      performance.mark('tracksy-workspace-ready');
      const started = performance.getEntriesByName('tracksy-mount-start').at(-1)?.startTime ?? 0;
      document.documentElement.dataset.tracksyHydrationMs = (performance.now()-started).toFixed(2);
      document.documentElement.dataset.tracksyBoot = w.resumed ? 'warm' : 'cold';
      finishBoot(w.resumed);
      if (canvas) unmeasure = measureWorkspace(canvas);
      if (native && !destroyed) {
        const { getCurrentWindow } = await import('@tauri-apps/api/window');
        const close = await getCurrentWindow().onCloseRequested(async e => { e.preventDefault();if(closing)return;closing=true;if(!await w.flush()){closing=false;return;}try{await historyFlush();await getCurrentWindow().destroy();}catch(error){closing=false;w.notify('Could not close safely: '+error);} });
        if (destroyed) close(); else unclose = close;
      }
    })().catch(e => { if (!destroyed) w.notify('Desktop setup failed: '+e); });
    const autosave = setInterval(() => w.flush(), 5000);
    return () => { destroyed = true; unsubscribe(); unclose(); unmeasure(); cancelAnimationFrame(frame); frame = 0; clearTimeout(idleTimer); clearTimeout(w.timer); clearTimeout(w.messageTimer); clearInterval(autosave); };
  });
</script>

{#snippet lyrics(fullscreen: boolean)}
  <section class="lyrics-stage" class:lyrics-fullscreen={fullscreen} aria-label={fullscreen ? 'Fullscreen lyrics' : native ? 'Lyrics' : 'Lyrics design preview'}>
    {#if fullscreen}<BassAura colors={paletteColors} energy={bass} playing={w.playback.status==='Playing'} wide/>{/if}
    <div class="lyrics-heading" inert={fullscreen && idle}>
      {#if fullscreen}<div class="lyrics-track"><strong>{w.selected?.title || 'Lyrics'}</strong><span>{w.selected?.artist || 'Select a track'}</span><LyricsDetails lyrics={lyricData} position={w.position}/></div>{:else}<h2>Lyrics</h2>{/if}
      <button bind:this={lyricsButton} aria-label={fullscreen ? 'Exit lyrics fullscreen' : 'Fullscreen lyrics'} title={fullscreen ? 'Back to music (Esc)' : 'Fullscreen lyrics'} onclick={() => layout(fullscreen ? 'studio' : 'lyrics')}>{#if fullscreen}<Minimize2 size={21}/>{:else}<Maximize2 size={18}/>{/if}</button>
    </div>
    <LyricsStage lyrics={lyricData} position={w.position} {fullscreen} onseek={n=>w.control('seek',n)} onretry={()=>lyricsRetry++}/>
  </section>
{/snippet}

<svelte:window oncontextmenu={e=>e.preventDefault()} onkeydown={keydown} onpointermove={activity} onpointerdown={activity} onfocus={activity} ondragend={clearCrateDrag} ondrop={clearCrateDrag} onblur={clearCrateDrag} onbeforeunload={() => { if (w.ready) w.flush(); }} />

{#if compact}
  <CompactPlayer {w} wave={wave} lyrics={lyricData} onexit={()=>setCompact(false)} onexpand={expandCompact}/>
{:else}
<div class="app-shell" style:--halo-one={cssColor(paletteColors[0])} style:--halo-two={cssColor(paletteColors[1])} aria-busy={!w.ready} inert={!w.ready} class:lyrics-mode={lyricsMode} class:theater={w.session.layout === 'theater'} class:crate-layout={w.session.layout === 'crate'} class:rail-collapsed={w.session.railCollapsed} class:idle class:workbench-full={tools === 'studio' || tools === 'metadata' || tools === 'overlap'} class:workbench-open={!!tools} class:searching={palette} style:--stage-width={w.session.paneWidth+'px'}>
  <header class="topbar" class:search-open={palette} inert={lyricsMode && idle} data-tauri-drag-region use:fullscreenTitlebar>
    <button class="brand" onclick={() => morph(() => { source('all'); layout('studio'); })}>tracksy<span>:</span></button>
    <nav class="top-navigation" aria-label="Main navigation">
      <button class:active={w.session.lens === 'tracks' && !info && !tools && w.session.source !== 'crate' && !activeCrate} onclick={() => morph(() => { info = ''; w.session.lens = 'tracks'; source('all'); layout('studio'); })}>Your music</button>
      <button class:active={w.session.lens === 'spines' && !info && !tools} onclick={() => morph(() => { tools = ''; info = ''; w.session.lens = 'spines'; w.session.scroll = 0; w.persist(); })}>Albums</button>
      <button class:active={!info && (tools === 'crates' || (!tools && !!activeCrate))} onclick={() => { if (!activeCrate) { const first = w.session.playlists.find(c=>c.id!=='saved-tracks'); if (first) w.session.activeCrate = first.id; } openTools('crates'); }}>Playlists</button>
      <button class:active={info === 'stats'} onclick={openStatistics}>Statistics</button><button class:active={info === 'settings'} onclick={()=>{tools='';info='settings';queueOpen=false;}}>Settings</button>
    </nav>
    <div class="command-search" class:expanded={palette}>
      {#if palette}
        <div class="command-input"><Search size={19}/><input bind:this={searchInput} bind:value={searchQuery} oninput={() => searchSelected = 0} onkeydown={searchKeydown} role="combobox" aria-label="Search commands and music" aria-expanded="true" aria-controls="command-results" aria-autocomplete="list" aria-activedescendant={matches.length ? 'command-'+searchSelected : undefined} placeholder="Search tracks, artists or commands"/><button aria-label="Collapse search" onclick={closePalette}><X size={18}/></button></div>
      {:else}
        <button bind:this={searchButton} class="command-launch" aria-label="Search music or commands" aria-expanded="false" aria-controls="search-drawer" onclick={openPalette}><Search size={19}/><span>Search music or commands</span><kbd>Ctrl K</kbd></button>
      {/if}
    </div>
    <div class="window-controls"><button aria-label="Minimize window" onclick={() => windowAction('minimize')}><Minus size={16}/></button>{#if !immersive}<button aria-label="Toggle fullscreen" title="Fullscreen (F11)" onclick={toggleFullscreen}><Maximize2 size={14}/></button>{/if}<button aria-label="Close window" onclick={() => windowAction('close')}><X size={19}/></button></div>
  </header>

  {#if palette}<SearchDrawer entries={matches} bind:selected={searchSelected} onselect={selectSearch}/>{/if}

  <div class="workspace-body">
    <aside class="crate-rail" aria-label="Playlists and sources">
      <button class="rail-toggle" aria-label={w.session.railCollapsed ? 'Expand sidebar' : 'Collapse sidebar'} aria-expanded={!w.session.railCollapsed} aria-keyshortcuts="Control+b" title={w.session.railCollapsed ? 'Expand sidebar (Ctrl+B)' : 'Collapse sidebar (Ctrl+B)'} onclick={toggleRail}>{#if w.session.railCollapsed}<PanelLeftOpen size={20}/>{:else}<PanelLeftClose size={20}/>{/if}</button>
      <nav aria-label="Library collections">
        <button class:active={w.session.source === 'all'} onclick={() => morph(() => { source('all'); layout('studio'); })} title="Library"><LibraryIcon size={21}/><span>Library</span></button>
        <button onclick={() => morph(() => { source('all'); layout('studio'); })} title="All tracks"><ListMusic size={21}/><span>All tracks</span></button>
        <button class:active={w.session.source === 'favorites'} onclick={() => source('favorites')} title="Favorites"><Heart size={21}/><span>Favorites</span></button>
      </nav>
      <div class="rail-section">
        <h3>Playlists</h3>
        {#each w.session.playlists.filter(c=>c.id!=='saved-tracks') as crate (crate.id)}
          <div class="rail-playlist-row" class:active={activeCrate?.id === crate.id}>
            <button class="rail-playlist-main" onclick={() => selectCrate(crate.id)} title={crate.name}>
              {#if crate.color}<i class="playlist-color-indicator" style:background={crate.color}></i>{:else}<ListMusic size={21}/>{/if}
              <span>{crate.name}</span><small>{crate.ids.length || ''}</small>
            </button>
            <button class="rail-edit-btn" aria-label={'Edit ' + crate.name} title={'Edit ' + crate.name} onclick={() => { selectCrate(crate.id); openTools('crates'); }}><Pencil size={13}/></button>
          </div>
        {/each}
        <button onclick={() => createCrate()} title="New playlist"><Plus size={21}/><span>New playlist</span></button>
      </div>
      <div class="rail-section">
        <h3>Import</h3>
        <button onclick={() => w.import()} disabled={w.importing} title="Import audio"><Plus size={21}/><span>{w.importing ? 'Importing…' : 'Import audio'}</span></button>
        <button onclick={() => w.import(true)} disabled={w.importing} title="Import folder"><Folder size={21}/><span>Import folder</span></button>
      </div>
      <nav class="rail-tools" aria-label="Music tools"><button onclick={() => openTools('studio')} title="Audio studio"><SlidersHorizontal size={21}/><span>Audio studio</span></button><button onclick={()=>setCompact(true)} title="Compact player"><Minimize2 size={21}/><span>Compact player</span></button><button onclick={openShortcuts} title="Keyboard shortcuts (?)"><Keyboard size={21}/><span>Shortcuts</span></button></nav>
      <div class="preview-note">{#if !native}<i></i><span>Design preview<br/><small>Illustrative library · no audio</small></span>{:else}<i></i><span>Saved on this device</span>{/if}</div>
    </aside>

    <main class="music-canvas" class:library-scroll={sharedScroll} bind:this={canvas} bind:clientHeight={canvasHeight} style:--workspace-height={canvasHeight+'px'}>
      {#if tools}{#key tools+toolIds.join(',')}<Workbench {w} {wave} {nextWave} view={tools} ids={toolIds} onclose={() => morph(() => tools = '')}/>{/key}{/if}
      {#if lyricsMode}
        {@render lyrics(true)}
      {:else if info === 'stats'}
        <Statistics {w} onback={() => morph(() => info = '')}/>
      {:else if info === 'settings'}
        <section class="settings-view" aria-label="Settings"><header><h1>Settings</h1><button onclick={()=>info=''}>Back to music</button></header>
        <AppearanceSettings value={w.session.appearance} onchange={value=>{w.session.appearance=value;w.persist();}}/>
        <section><h2>Library</h2><p>Music and playlists are saved on this device.</p><button onclick={()=>w.import()}>Import files</button><button onclick={()=>w.import(true)}>Import folder</button></section>
        <section><h2>Playback</h2><label><input type="checkbox" checked={w.session.mix.enabled} onchange={e=>w.setMix({...w.session.mix,enabled:e.currentTarget.checked})}/>Crossfade</label><button onclick={()=>openTools('overlap')}>Mix settings</button><button onclick={()=>openTools('studio')}>Audio studio</button></section>
        <section><h2>Window and controls</h2><button onclick={()=>setCompact(true)}>Compact player</button><button onclick={openShortcuts}>Keyboard shortcuts</button><p>F11 toggles fullscreen. Esc returns to the previous view.</p></section></section>
      {:else if info === 'shortcuts'}
        <Shortcuts onclose={()=>morph(()=>info='')}/>
      {:else}
      {#if w.session.layout !== 'crate'}
        <section class="now-stage" aria-label="Now playing">
          <div class="main-art" class:playing={w.playback.status === 'Playing'}>
            <BassAura colors={paletteColors} energy={bass} playing={w.playback.status==='Playing'}/>
            {#if w.selected}<Sleeve track={w.selected} large/>{:else}<div class="blank-art"><Disc3 size={68} strokeWidth={1}/></div>{/if}
            <button class="art-expand" aria-label={w.session.layout === 'theater' ? 'Exit song fullscreen' : 'Fullscreen current song'} onclick={() => layout(w.session.layout === 'theater' ? 'studio' : 'theater')}>{#if w.session.layout === 'theater'}<Minimize2 size={18}/>{:else}<Maximize2 size={18}/>{/if}</button>
          </div>
          <div class="record-story"><div class="now-details">
            {#if w.selected}
              <div class="track-title-line"><h1>{w.selected.title}</h1><button class="favorite-button" class:liked={w.session.favorites.includes(w.selected.id)} aria-label="Favorite current track" aria-pressed={w.session.favorites.includes(w.selected.id)} onclick={() => w.favorite(w.selected!.id)}><Heart size={23} fill={w.session.favorites.includes(w.selected.id) ? 'currentColor' : 'none'}/></button></div><button class="artist-link" onclick={() => { w.session.search = w.selected!.artist; w.session.scroll = 0; w.persist(); }}>{w.selected.artist}</button><p>{w.selected.album}</p>
              <div class="now-actions"><span class="source-tag">{w.selected.source.type === 'Local' ? 'Local' : 'Spotify'} · {w.selected.codec}{w.selected.sample_rate ? ' · '+ w.selected.sample_rate / 1000 +' kHz' : ''}</span></div>
              <LyricsDetails lyrics={lyricData} position={w.position}/>
            {:else}<h1>No track selected</h1><p>Select a track or import audio.</p><button class="primary" onclick={() => w.import()}><Plus size={18}/>Import audio</button>{/if}
          </div>
          {@render lyrics(false)}</div>
        </section>
      {/if}

      {#if w.session.layout !== 'theater'}
        <div class="collection-workspace">
          <section class="collection-pane" aria-label="Library">
            <header class="collection-header"><div><h2>{sourceName === 'The collection' ? 'Your collection' : sourceName}</h2>{#if activeCrate?.description}<p class="playlist-header-desc">{activeCrate.description}</p>{/if}<small>{collectionSummary(visible)}</small></div><div class="collection-actions"><div class="lens-switch"><button class:active={w.session.lens === 'tracks'} onclick={() => morph(() => { w.session.lens = 'tracks'; w.session.scroll = 0; w.persist(); })}><ListMusic size={16}/>Tracks</button><button class:active={w.session.lens === 'spines'} onclick={() => morph(() => { w.session.lens = 'spines'; w.session.scroll = 0; w.persist(); })}><Disc3 size={16}/>Vinyl spines</button></div><button class="filter-toggle" class:active={filters} aria-label="Filter collection" onclick={() => morph(() => filters = !filters)}><SlidersHorizontal size={21}/></button></div></header>
            <div class="crate-tabs" aria-label="Playlists"><button class:active={!activeCrate} onclick={() => source('all')}>Collection</button>{#each w.session.playlists.filter(c=>c.id!=='saved-tracks') as crate (crate.id)}<button class:active={activeCrate?.id === crate.id} onclick={() => selectCrate(crate.id)}>{#if crate.color}<i class="tab-color-dot" style:background={crate.color}></i>{/if}{crate.name}</button>{/each}<button onclick={() => createCrate()}>+ Playlist</button></div>
            <CrateDropShelf ids={crateDrag} crates={w.session.playlists} onsave={saveDragged} oncancel={clearCrateDrag}/>
            <div class="collection-options"><button onclick={() => { w.session.groupBy = w.session.groupBy === 'none' ? 'album' : w.session.groupBy === 'album' ? 'artist' : 'none'; w.session.scroll = 0; w.persist(); }}>Group: {w.session.groupBy}</button><button aria-pressed={w.session.details} onclick={() => { w.session.details = !w.session.details; w.session.scroll = 0; w.persist(); }}>Detailed rows</button><button onclick={() => selection = visible.map(t => t.id)}>Select all</button>{#if activeCrate}<button onclick={() => openTools('crates')}>Playlist settings</button>{/if}</div>
            {#if selection.length}<div class="selection-tools"><strong>{selection.length} selected</strong><button onclick={() => openTools('metadata',selection)}>Edit details</button>{#each w.session.playlists.filter(c=>c.id!=='saved-tracks') as c}<button onclick={() => w.saveToCrate(c.id,selection)}>+ {c.name}</button>{/each}<button onclick={() => createCrate()}>+ New playlist</button>{#if activeCrate}<button onclick={() => { w.removeFromCrate(activeCrate!.id, selection); selection = []; }}>Remove from playlist</button>{/if}<button onclick={() => selection = []}>Clear selection</button></div>{/if}
            {#if filters || w.session.search}<div class="filter-bar"><Search size={16}/><input aria-label="Filter library" placeholder="Filter by title, artist, album or format" bind:value={w.session.search} oninput={() => { w.session.scroll = 0; w.persist(); }}/>{#if w.session.search}<button aria-label="Clear library filter" onclick={() => { w.session.search = ''; w.session.scroll = 0; w.persist(); }}><X size={16}/></button>{/if}{#each ['FLAC','MP3','WAV'] as format}<button class:active={w.session.search.toUpperCase() === format} onclick={() => { w.session.search = format; w.session.scroll = 0; w.persist(); }}>{format}</button>{/each}</div>{/if}
            <Library density={w.session.appearance.density} ontrackdrag={startCrateDrag} scrollRoot={sharedScroll ? canvas : undefined} groupBy={w.session.groupBy} details={w.session.details} ratings={w.session.ratings} {selection} onselect={toggleSelection} tracks={visible} active={w.selected?.id} favorites={w.session.favorites} lens={w.session.lens} bind:scroll={w.session.scroll} onplay={t => w.play(t, visible)} onqueue={t => w.enqueue(t)} onfavorite={id => w.favorite(id)} oncontext={contextMenu} onimport={() => w.import()} actionTrack={context?.track ?? null}>
              {#snippet actions(track)}
                <section class="track-actions" aria-label={'Actions for '+track.title} use:panelFocus={context?.track.id === track.id}><header><button class="panel-close" aria-label="Close track actions" onclick={() => context = null}><X size={16}/></button></header><div><button onclick={() => { void w.enqueue(track, true); context = null; }}><CornerUpRight size={17}/>Play next</button>{#each w.session.playlists.filter(c=>c.id!=='saved-tracks').slice(0,2) as c}<button onclick={() => { w.saveToCrate(c.id, [track.id]); context = null; }}><Plus size={17}/>{c.name}</button>{/each}<button onclick={() => { w.createCrate([track.id]); context = null; openTools('crates'); }}><Plus size={17}/>New playlist</button><button onclick={() => { w.session.search = track.artist; w.session.scroll = 0; w.persist(); context = null; }}><Search size={17}/>More by artist</button><button onclick={() => openTools('metadata',[track.id])}>Edit details</button></div></section>
              {/snippet}
            </Library>
          </section>
          <button class="pane-divider" aria-label="Resize queue pane using arrow keys" onpointerdown={resize} onkeydown={resizeKey}><span></span></button>
          <div class="queue-slot" use:queueAnchor={queueOpen}><aside id="queue-panel" class="up-next" class:queue-open={queueOpen} aria-label={queueOpen?'Expanded Up next':'Up next'}>
            <QueueView tracks={queueTracks} current={w.current} expanded={queueOpen} onplay={i=>w.replaceQueue(w.queue,i,0,true)} onmove={reorderQueue} onremove={removeQueue} onclose={()=>queueOpen?closeQueue():showQueue()}/>
          </aside></div>
        </div>
      {/if}

      {/if}
    </main>

  </div>

  <footer class="player-deck" inert={lyricsMode && idle}>
    <div class="workspace-status" class:has-message={!!w.message} role="status" aria-live="polite">{#if w.message}<Check size={14}/>{w.message}{/if}</div>
    <Ribbon trackId={w.selected?.id || ''} loopAvailable={w.selected?.source.type === 'Local'} phrase={w.phraseLoop} onloop={range=>w.control('loop',range && {trackId:w.selected!.id,...range})} {nextWave} incomingStart={w.session.mix.incomingStart} preparing={native && w.playback.status === 'Playing' && !w.flowing} pending={wavePending} overlapEnabled={w.session.mix.enabled} overlapSeconds={w.session.mix.seconds} oninspect={() => openTools('overlap')} names={Object.fromEntries((w.selected ? w.session.bookmarkDetails[w.selected.id] || [] : []).map(b => [b.position,b.name]))} {wave} position={w.position} duration={w.playback.duration_ms} pins={activePins} onseek={n => w.control('seek', Math.floor(n))} onbookmark={() => w.bookmark()} {native} next={nextTrack}/>
    <div class="transport-row">
      <div class="player-left">
      {#if w.selected}<div class="mini-now-playing" aria-label="Now playing summary"><strong title={w.selected.title}>{w.selected.title}</strong><span title={w.selected.artist}>{w.selected.artist}</span></div>{/if}

      </div>
      <div class="transport-controls"><button class:enabled={w.session.shuffle} aria-label="Toggle shuffle" aria-pressed={w.session.shuffle} onclick={() => w.control('shuffle', !w.session.shuffle)}><Shuffle size={23}/></button><button aria-label="Previous track" disabled={!w.selected} onclick={() => w.control('previous')}><SkipBack size={26} fill="currentColor"/></button><button class="play-button" aria-label={w.playback.status === 'Playing' ? 'Pause playback' : 'Play playback'} disabled={!w.selected} onclick={() => w.control('toggle')}>{#if w.playback.status === 'Playing'}<Pause size={29} fill="currentColor"/>{:else}<Play size={29} fill="currentColor"/>{/if}</button><button aria-label="Next track" disabled={!nextTrack} onclick={() => w.control('next')}><SkipForward size={26} fill="currentColor"/></button><button class:enabled={w.session.repeat !== 'Off'} aria-label={'Repeat mode: '+w.session.repeat} onclick={() => w.control('repeat', w.session.repeat === 'Off' ? 'All' : w.session.repeat === 'All' ? 'One' : 'Off')}><Repeat2 size={23}/>{#if w.session.repeat === 'One'}<span class="repeat-one">1</span>{/if}</button></div>
      <div class="transport-right"><button class="queue-button" class:drop-active={dragging} aria-label={'Open queue, '+w.queue.length+' tracks'} aria-expanded={queueOpen} aria-controls="queue-panel" ondragover={e => { e.preventDefault(); dragging = true; }} ondragleave={() => dragging = false} ondrop={dropTrack} onclick={() => queueOpen ? closeQueue() : showQueue()}><ListMusic size={27}/><span>{w.queue.length}</span></button><Volume2 size={23}/><input class="volume-slider" aria-label="Volume" type="range" min="0" max="1" step="0.01" value={w.playback.volume} oninput={e => w.control('volume', Number(e.currentTarget.value))}/></div>
    </div>
  </footer>
</div>
{/if}
