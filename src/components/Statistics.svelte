<script lang="ts">
  import {onMount,tick} from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import Play from '@lucide/svelte/icons/play';
  import ArtistGateway from './ArtistGateway.svelte';
  import Sleeve from './Sleeve.svelte';
  import {panelFocus} from '../lib/focus';
  import {native,history} from '../lib/client';
  import type {HistorySummary} from '../lib/history';
  import type {Workspace} from '../lib/workspace.svelte';
  let {w,onback}:{w:Workspace;onback:()=>void}=$props();
  let data=$state<HistorySummary|null>(null),error=$state(''),loading=$state(native),hour=$state(new Date().getHours());
  let artist=$state('');
  let root:HTMLElement;
  let alive=true,busy=false;
  const duration=(ms:number)=>ms<60000?Math.floor(ms/1000)+' sec':ms<3600000?Math.floor(ms/60000)+' min':(ms/3600000).toFixed(1)+' h';
  const date=(ms:number)=>new Date(ms).toLocaleDateString(undefined,{day:'numeric',month:'short',year:'numeric'});
  let albums=$derived(new Set(w.tracks.map(t=>t.artist+'\0'+t.album)).size);
  let hours=$derived(Array.from({length:24},(_,i)=>data?.hours.find(h=>h.hour===i)||{hour:i,listened_ms:0,plays:0,top_artist:null}));
  let max=$derived(Math.max(1,...hours.map(h=>h.listened_ms)));
  let ranked=$derived(data?.top_tracks.slice(0,8)||[]);
  let playable=$derived(ranked.flatMap(t=>{const track=w.byId.get(t.id);return track?[track]:[];}));
  let artistMax=$derived(Math.max(1,...(data?.top_artists.map(a=>a.listened_ms)||[])));
  async function closeArtist(){const name=artist;artist='';await tick();Array.from(root.querySelectorAll('button')).find(b=>b.getAttribute('aria-label')==='Explore '+name+' gateway')?.focus();}
  function play(id:string){const track=w.byId.get(id);if(track)void w.play(track,playable);}
  async function refresh(){
    if(busy||!native)return;
    busy=true;
    try{const result=await history();if(alive){data=result;error='';}}
    catch(e){if(alive)error=String(e);}
    finally{busy=false;if(alive)loading=false;}
  }
  onMount(()=>{void refresh();const timer=setInterval(refresh,15000);return()=>{alive=false;clearInterval(timer);};});
</script>

<section bind:this={root} class="statistics-view" aria-label="Statistics" use:panelFocus>
  {#if artist}
    {#key artist}<ArtistGateway {artist} {w} onclose={closeArtist}/>{/key}
  {:else}
    <header class="statistics-heading"><div><span class="view-label">All time · On this device</span><h1>Statistics</h1><p>{data?.started_at?'Recorded since '+date(data.started_at):'Your recorded listening history.'}</p></div><button class="back-music" onclick={onback}><ArrowLeft size={17}/>Back to music</button></header>
    {#if error}<p class="history-error" role="alert">History unavailable: {error} <button onclick={refresh}>Try again</button>{#if data}<small>Showing the last loaded history.</small>{/if}</p>{/if}
    {#if loading}<p role="status">Loading history…</p>{/if}
    <dl class="listening-totals" aria-label="Collection totals">
      <div class="total-time"><dt>Time listening</dt><dd>{data?duration(data.listened_ms):'—'}</dd></div>
      <div><dt>Qualifying plays</dt><dd>{data?data.play_count.toLocaleString():'—'}</dd><small>30 seconds or more</small></div>
      <div><dt>Tracks</dt><dd>{w.tracks.length.toLocaleString()}</dd></div>
      <div><dt>Albums</dt><dd>{albums.toLocaleString()}</dd></div>
    </dl>
    {#if !loading&&!error&&!data?.play_count}<div class="history-empty"><AudioLines size={26}/><div><h2>No qualifying plays yet.</h2><p>{native?'Plays count after 30 seconds. Pauses and seeking do not add listening time.':'Listening history is available in the desktop app.'}</p></div></div>{/if}
    {#if data}
    <section class="hourly-section" aria-label="Hourly listening activity">
      <header><div><span class="view-label">Daily rhythm</span><h2>By hour</h2></div><div class="hour-detail" aria-label="Selected listening hour"><strong>{String(hour).padStart(2,'0')}:00 <span>· {duration(hours[hour].listened_ms)}</span></strong><small>{hours[hour].top_artist||'No recorded activity'} · {hours[hour].plays} plays</small></div></header>
      <div class="hour-grid" aria-label="Listening hour">
        {#each hours as h}
          <button aria-label={'Listening at '+String(h.hour).padStart(2,'0')+':00'} aria-pressed={hour===h.hour} onclick={()=>hour=h.hour}>
            <span class="hour-bar" aria-hidden="true"><i style:height={h.listened_ms?Math.max(5,h.listened_ms/max*100)+'%':'2px'}></i></span><span>{String(h.hour).padStart(2,'0')}</span>
          </button>
        {/each}
      </div>
      <p class="section-note">Local hour · All recorded days combined</p>
    </section>
    <div class="rankings">
      <section class="track-ranking"><header><div><span class="view-label">Tracks</span><h2>Most played</h2></div><small>By listening time</small></header>
        <ol>{#each ranked as t,i (t.id)}
          <li><button aria-label={'Play '+t.title} disabled={!w.byId.has(t.id)} onclick={()=>play(t.id)}>
            <span class="rank">{String(i+1).padStart(2,'0')}</span>
            <span class="ranking-cover">{#if w.byId.get(t.id)}<Sleeve track={w.byId.get(t.id)!}/>{:else}<AudioLines size={19}/>{/if}<span class="ranking-play"><Play size={16}/></span></span>
            <span class="rank-name"><strong>{t.title}</strong><small>{t.artist}{!w.byId.has(t.id)?' · Unavailable':''}</small></span>
            <span class="rank-total"><strong>{duration(t.listened_ms)}</strong><small>{t.plays} plays</small></span>
          </button></li>
        {:else}<li class="ranking-empty">No qualifying plays.</li>{/each}</ol>
      </section>
      <section class="artist-history"><header><div><span class="view-label">Artists</span><h2>Most heard</h2></div><small>Open listening history</small></header>
        {#each data?.top_artists.slice(0,8)||[] as a}
          <button class="artist-row" onclick={()=>artist=a.artist} aria-label={'Explore '+a.artist+' gateway'} style:--share={a.listened_ms/artistMax*100+'%'}><span><strong>{a.artist}</strong><small>{a.plays} plays</small></span><span>{duration(a.listened_ms)} <b aria-hidden="true">↗</b></span></button>
        {:else}<p class="ranking-empty">No qualifying plays.</p>{/each}
      </section>
    </div>
    <section class="learned-preferences"><header><div><span class="view-label">Experimental · Local learning</span><h2>Listening estimates</h2></div><small>No automatic queue changes</small></header><p class="section-note">Estimates from 30-second listens and early skips, with at least three recorded outcomes per track. These are not ratings or measured accuracy.</p>
      <div class="estimates">{#each data?.learned_preferences?.slice(0,6)||[] as t}<article><strong>{t.title}</strong><small>{t.artist}</small><div><b>{Math.round(t.score*100)}<span>%</span></b><small>{t.examples} outcomes{t.listens!==undefined&&t.skips!==undefined?' · '+t.listens+' listens · '+t.skips+' early skips':''}</small></div></article>{:else}<p class="ranking-empty">More recorded outcomes are needed.</p>{/each}</div>
    </section>
    <section class="listening-patterns"><header><div><span class="view-label">Recorded patterns</span><h2>Skips and repeats</h2></div></header><div>{#each [{title:'Repeated skips',items:data?.instant_skips||[],reason:'Three consecutive skips before 15 seconds.'},{title:'Consecutive replays',items:data?.obsessions||[],reason:'Repeated qualifying plays in sequence.'},{title:'Not played in 90 days',items:data?.ghost_favorites||[],reason:'At least five qualifying plays before the gap.'}] as pattern}<article><h3>{pattern.title}</h3><p class="section-note">{pattern.reason}</p>{#each pattern.items.slice(0,3) as t}<div><strong>{t.title}</strong><small>{t.artist}</small></div>{:else}<small>No matching tracks.</small>{/each}</article>{/each}</div></section>
    {/if}
  {/if}
</section>

<style>
  .statistics-view{--stats-accent:var(--accent,#ffb7c5);padding:28px clamp(16px,3vw,42px) 48px;container-type:inline-size;color:#eee7e6}
  .statistics-view h1{font-size:clamp(30px,3.5vw,48px);line-height:1.1;letter-spacing:-1.5px;margin:9px 0}
  .statistics-heading{align-items:center}.statistics-heading p{font-size:12px;margin:10px 0 0;color:#91a0b3}
  .back-music{display:flex;align-items:center;gap:8px;flex:none;min-height:44px}
  .view-label{color:var(--stats-accent);font-size:10px;letter-spacing:.06em}
  .listening-totals{display:grid;grid-template-columns:1.4fr repeat(3,1fr);gap:24px;margin:30px 0 26px;padding:24px 0;border-block:1px solid #ffffff0d}
  .listening-totals dt{font-size:12px;color:#94a1b1}.listening-totals dd{font-size:clamp(28px,3vw,42px);font-weight:550;letter-spacing:-1px;margin:9px 0 0;font-variant-numeric:tabular-nums}.total-time dd{color:var(--stats-accent)}
  .listening-totals small{display:block;margin-top:4px;font-size:10px;color:#7f8da1}
  section>header{display:flex;align-items:center;justify-content:space-between;gap:16px}
  section>header h2{font-size:22px;letter-spacing:-.5px;margin:6px 0 0}section>header>small{font-size:10px;color:#8b99ad;text-align:right}
  .hour-detail{text-align:right;min-width:0}.hour-detail strong{font-size:14px;font-weight:500}.hour-detail strong span{color:var(--stats-accent)}.hour-detail small{display:block;font-size:10px;color:#94a1b1;margin-top:6px}
  .hour-grid{display:grid;grid-template-columns:repeat(12,minmax(0,1fr));gap:5px;margin-top:20px}
  .hour-grid button{min-width:44px;min-height:80px;display:flex;flex-direction:column;align-items:center;gap:7px;padding:7px 6px;border-radius:6px;color:#8996a8;font-size:10px;font-variant-numeric:tabular-nums;transition:background .18s,color .18s}
  .hour-bar{display:flex;align-items:flex-end;justify-content:center;height:46px;width:100%;border-bottom:1px solid #ffffff08}.hour-bar i{display:block;width:100%;max-width:26px;background:rgb(var(--accent-rgb,255 183 197) / 0.27843);border-radius:3px 3px 0 0;transition:height .3s,background .2s}
  .hour-grid button:hover,.hour-grid button[aria-pressed=true]{background:#ffffff05;color:var(--stats-accent)}.hour-grid button[aria-pressed=true] .hour-bar i{background:var(--stats-accent)}
  .section-note{font-size:11px;line-height:1.7;color:#91a0b3;margin:12px 0}.rankings{display:grid;grid-template-columns:1.3fr 1fr;gap:32px;margin-top:24px;padding-top:26px;border-top:1px solid #ffffff0d}
  .rankings ol{list-style:none;padding:0;margin:18px 0 0}.track-ranking li>button{display:flex;align-items:center;gap:12px;text-align:left;width:100%;min-height:66px;border-bottom:1px solid #ffffff07;padding:8px 0}
  .track-ranking li>button:hover{background:#ffffff03}.track-ranking li>button:disabled{opacity:.55}.rank{color:#718096;font-size:10px;min-width:17px;font-variant-numeric:tabular-nums}
  .ranking-cover{width:42px;height:42px;flex:none;display:grid;place-items:center;position:relative;background:#ffffff06;border-radius:6px;overflow:hidden}.ranking-cover :global(.sleeve){width:100%;height:100%;border-radius:0}
  .ranking-play{position:absolute;inset:0;display:grid;place-items:center;background:#11151b99;opacity:0;transition:opacity .15s}.track-ranking button:hover .ranking-play,.track-ranking button:focus-visible .ranking-play{opacity:1}
  .rank-name{flex:1;min-width:0}.rank-name strong,.rank-name small{display:block;white-space:nowrap;text-overflow:ellipsis;overflow:hidden}.rank-name strong{font-size:13px;font-weight:500}.rank-name small,.rank-total small{font-size:10px;color:#91a0b3;margin-top:5px}
  .rank-total{text-align:right;flex:none;font-variant-numeric:tabular-nums}.rank-total strong,.rank-total small{display:block}.rank-total strong{font-size:12px;font-weight:450;color:#c3acb6}
  .artist-history>header{margin-bottom:18px}.artist-row{position:relative;display:flex;align-items:center;justify-content:space-between;gap:12px;text-align:left;min-height:66px;width:100%;border-bottom:1px solid #ffffff08}
  .artist-row::after{content:'';position:absolute;bottom:0;left:0;width:var(--share);height:1px;background:var(--stats-accent);opacity:.4}.artist-row strong{font-size:14px;font-weight:500;display:block;overflow-wrap:anywhere}.artist-row small{display:block;margin-top:6px;font-size:10px;color:#91a0b3}.artist-row>span:last-child{font-size:11px;white-space:nowrap;color:#9ba7b8}.artist-row b{font-weight:400;margin-left:10px;color:var(--stats-accent)}.artist-row:hover strong{color:var(--stats-accent)}
  .learned-preferences,.listening-patterns{padding-top:26px;margin-top:28px;border-top:1px solid #ffffff0d}.estimates{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:12px 24px}.estimates article{padding:15px 0;border-bottom:1px solid #ffffff08;min-width:0}.estimates article>strong{display:block;font-size:13px;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.estimates small{font-size:10px;color:#91a0b3;display:block;margin-top:5px}.estimates article>div{display:flex;align-items:center;gap:12px;margin-top:12px}.estimates b{font-size:23px;color:var(--stats-accent);font-weight:500}.estimates b span{font-size:12px;margin-left:2px}
  .listening-patterns>div{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:28px;margin-top:20px}.listening-patterns h3{font-size:14px;font-weight:500;margin:0}.listening-patterns article>div{margin:14px 0}.listening-patterns strong,.listening-patterns small{display:block;font-size:12px;font-weight:450;overflow-wrap:anywhere}.listening-patterns small{color:#91a0b3;font-size:10px;margin-top:5px}
  .ranking-empty{color:#8392a7;font-size:12px;padding:20px 0}.history-empty{display:flex;align-items:center;gap:16px;padding:15px 0 24px;color:var(--stats-accent)}.history-empty h2{font-size:17px;margin:0 0 7px}.history-empty p{font-size:11px;color:#91a0b3;line-height:1.7;margin:0}.history-error{padding:12px 0;font-size:12px;color:#e7a5ad}.history-error button{min-height:44px;padding:0 12px;text-decoration:underline}.history-error small{display:block;color:#91a0b3}
  @container(max-width:650px){.rankings{grid-template-columns:1fr}.estimates{grid-template-columns:repeat(2,minmax(0,1fr))}.hour-grid{grid-template-columns:repeat(6,minmax(0,1fr))}.listening-totals{gap:16px;grid-template-columns:repeat(2,1fr)}.listening-patterns>div{grid-template-columns:1fr}.hour-detail{max-width:60%}.statistics-heading{align-items:flex-start}.back-music{font-size:11px}}
  @media(prefers-reduced-motion:reduce){.hour-grid button,.hour-bar i,.ranking-play{transition:none}}
</style>
