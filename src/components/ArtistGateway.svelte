<script lang="ts">
  import {onMount} from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Play from '@lucide/svelte/icons/play';
  import {artistHistory} from '../lib/client';
  import type {ArtistHistory} from '../lib/history';
  import type {Workspace} from '../lib/workspace.svelte';
  import {panelFocus} from '../lib/focus';
  let {artist,w,onclose}:{artist:string;w:Workspace;onclose:()=>void}=$props();
  let data=$state<ArtistHistory|null>(null),loading=$state(true),error=$state('');
  let alive=true;
  const date=(ms:number)=>new Date(ms).toLocaleString(undefined,{year:'numeric',month:'short',day:'numeric',hour:'2-digit',minute:'2-digit',second:'2-digit',timeZoneName:'short'});
  async function load(){
    loading=true;error='';
    try {
      const page=await artistHistory(artist,data?.next);
      if(!alive)return;
      const known=new Set(data?.tracks.map(t=>t.id));
      data=data?{...page,tracks:[...data.tracks,...page.tracks.filter(t=>!known.has(t.id))]}:page;
    }catch(e){if(alive)error=String(e);}
    finally{if(alive)loading=false;}
  }
  function play(id:string){const track=w.byId.get(id);if(track)void w.play(track,w.tracks.filter(t=>t.artist===artist||t.id===id));}
  onMount(()=>{void load();return()=>{alive=false;};});
</script>

<section class="gateway" aria-label={'Artist gateway for '+artist} use:panelFocus>
  <header><div><span class="view-label">Artist gateway</span><h2>{artist}</h2></div><button onclick={onclose}><ArrowLeft size={16}/>All statistics</button></header>
  <p class="explanation">Catalog history from visits of at least 30 seconds. Times use this device’s time zone.</p>
  {#if data?.tracks[0]}
    {@const first=data.tracks[0]}
    <div class="first-listen"><span class="view-label">First recorded qualifying listen</span><h3>{first.title}</h3><time datetime={new Date(first.first_at).toISOString()}>{date(first.first_at)}</time><p>{data.track_count} songs discovered · {data.plays} qualifying plays</p></div>
    <ol class="lineage" aria-label="Catalog discovery timeline">
      {#each data.tracks as track,i (track.id)}
        <li class:gateway-song={i===0}>
          {#if i===0 || track.album!==data.tracks[i-1].album}<span class="album-branch">{track.album||'Album not tagged'}</span>{/if}
          <div><span class="node" aria-hidden="true"></span><div class="track"><strong>{track.title}</strong><time datetime={new Date(track.first_at).toISOString()}>{date(track.first_at)}</time></div><small>{track.plays} {track.plays===1?'play':'plays'}</small><button aria-label={'Play '+track.title} disabled={!w.byId.has(track.id)} title={w.byId.has(track.id)?'Play from your current collection':'This track is no longer in your collection'} onclick={()=>play(track.id)}><Play size={16}/></button></div>
        </li>
      {/each}
    </ol>
    <footer><span>{data.tracks.length} of {data.track_count} discovered songs · Qualifying visits only</span>{#if data.next}<button disabled={loading} onclick={load}>{loading?'Loading…':'Load more'}</button>{/if}</footer>
  {:else if !loading && !error}<p>No qualifying listens have been recorded for this artist yet.</p>{/if}
  {#if loading}<p role="status">Loading artist history…</p>{/if}
  {#if error}<p role="alert">Artist history could not be loaded: {error} <button onclick={load}>Try again</button></p>{/if}
</section>

<style>
  .gateway header>div{min-width:0}.gateway h2,.first-listen h3,.album-branch{overflow-wrap:anywhere}.gateway footer button{min-height:44px}
  .gateway{padding:28px 0;animation:arrive .22s ease-out}.gateway header{display:flex;justify-content:space-between;align-items:center;gap:20px}.gateway h2{font-size:38px;margin:8px 0}.gateway header button{display:flex;align-items:center;gap:8px;color:#aeb8c9;font-size:12px;flex:none;min-height:44px}.explanation{color:#8998ad;max-width:650px;font-size:12px;line-height:1.8}.first-listen{margin:30px 0 20px;padding:24px 28px;border-left:2px solid var(--accent);background:linear-gradient(90deg,rgb(var(--accent-rgb,255 183 197) / 0.04314),transparent)}.first-listen h3{font-size:25px;margin:9px 0}.first-listen time{font-size:13px;color:#d3bcc6}.first-listen p{font-size:11px;color:#92a2b5;margin-bottom:0}.lineage{list-style:none;padding:0 0 0 20px;margin:0;max-width:900px}.lineage li{border-left:1px solid rgb(var(--accent-rgb,255 183 197) / 0.17255);padding:0 0 0 26px}.album-branch{display:block;padding:22px 0 7px;font-size:10px;text-transform:uppercase;letter-spacing:.12em;color:#b6a6b0}.lineage li>div{display:flex;align-items:center;position:relative;gap:16px;padding:12px 0}.node{position:absolute;left:-30px;width:7px;height:7px;border-radius:50%;background:#8a6b79}.gateway-song .node{background:var(--accent);box-shadow:0 0 14px rgb(var(--accent-rgb,255 183 197) / 0.28235)}.track{flex:1;min-width:0}.track strong{display:block;font-size:14px;overflow-wrap:anywhere}.track time{display:block;margin-top:5px;font-size:10px;color:#8192a9}.lineage small{color:#9cabbc;font-size:11px;white-space:nowrap}.lineage button{display:grid;place-items:center;width:44px;height:44px;border-radius:10px;color:var(--accent);background:rgb(var(--accent-rgb,255 183 197) / 0.04314)}.lineage button:disabled{opacity:.35}.gateway footer{display:flex;justify-content:space-between;align-items:center;gap:16px;margin:24px 0;font-size:11px;color:#8998ad}.gateway footer button,.gateway [role=alert] button{color:var(--accent);padding:8px}.gateway [role=status]{color:#94a3b8;font-size:12px}@keyframes arrive{from{opacity:0;transform:translateY(5px)}to{opacity:1;transform:none}}@media(prefers-reduced-motion:reduce){.gateway{animation:none}}@media(max-width:700px){.gateway h2{font-size:28px}.gateway header{align-items:flex-start}.first-listen{padding:18px}.lineage{padding-left:4px}.lineage li{padding-left:18px}.node{left:-22px}}
</style>
