<script lang="ts">
  import {onDestroy} from 'svelte';
  import {native,saveSoundProfile} from '../lib/client';
  import {readCapsuleFile,saveCapsuleFile,fingerprintTracks,type FingerprintProgress} from '../lib/playlist-files';
  import {parseCapsule,serializeCapsule,capsuleForPlaylist,prepareCapsuleImport,matchCapsule,capsuleLimit,type Capsule,type CapsuleMatch} from '../lib/capsule';
  import {filterTracks,formatTime,type Crate} from '../lib/model';
  import type {Workspace} from '../lib/workspace.svelte';
  import {morph} from '../lib/motion';
  let {w,list}:{w:Workspace;list?:Crate}=$props();
  let mode=$state<''|'import'|'export'>(''),raw=$state(''),output=$state(''),document=$state.raw<Capsule|null>(null);
  let matches=$state.raw<CapsuleMatch[]>([]),resolved=$state<(string|null)[]>([]),page=$state(0),expanded=$state(-1),query=$state('');
  let busy=$state(''),error=$state(''),notice=$state(''),notes=$state<string[]>([]),progress=$state<FingerprintProgress>({done:0,total:0});
  let currentSound=$state(false),withHashes=$state(true),withBookmarks=$state(true),replaceId=$state(''),savePending=$state(false),profileSaved=$state(false);
  let alive=true,revision=0;
  let controller=$state<AbortController|null>(null);
  let hashes=new Map<string,string>(),manual=new Set<number>();
  let matched=$derived(resolved.filter(Boolean).length);
  let pages=$derived(Math.max(1,Math.ceil((document?.entries.length||0)/25)));
  let searchResults=$derived(query.trim()?filterTracks(w.tracks,'all',query,[],[]).slice(0,8):[]);
  const reasons={fingerprint:'File fingerprint',spotify:'Spotify identity',library:'Library reference',metadata:'Metadata suggestion',missing:'Unresolved'};
  onDestroy(()=>{alive=false;revision++;controller?.abort();});
  function stop(){revision++;controller?.abort();controller=null;busy='';notice='Cancelled';}
  function close(){stop();morph(()=>{mode='';document=null;raw='';output='';error='';notice='';savePending=false;});}
  function assignMatches(){
    if(!document)return;
    const found=matchCapsule(document,w.tracks,hashes),used=new Set<string>(),next:(string|null)[]=Array(document.entries.length).fill(null);
    for(const i of manual){const id=resolved[i];if(id&&w.byId.has(id)&&!used.has(id)){next[i]=id;used.add(id);}}
    found.forEach((m,i)=>{if(!manual.has(i)&&m.total===1&&m.reason!=='metadata'&&!used.has(m.candidates[0].id)){next[i]=m.candidates[0].id;used.add(m.candidates[0].id);}});
    matches=found;resolved=next;
  }
  function review(value=raw,replace=''){
    error='';notice='';
    try{const parsed=parseCapsule(value);morph(()=>{mode='import';raw=value;document=parsed;replaceId=replace;resolved=[];manual=new Set();page=0;expanded=-1;savePending=false;profileSaved=false;assignMatches();});}
    catch(e){error=String(e);document=null;}
  }
  function choose(index:number,id:string|null){manual.add(index);resolved[index]=id;expanded=-1;query='';}
  function reviewSaved(){
    if(!list)return;
    try{review(serializeCapsule(capsuleForPlaylist(list,w.tracks,w.snapshot(),hashes)),list.id);}catch(e){error=String(e);}
  }
  async function read(){
    if(busy)return;busy='Opening capsule';error='';
    try{const value=await readCapsuleFile();if(alive&&value)review(value);}
    catch(e){if(alive)error=String(e);}finally{if(alive)busy='';}
  }
  async function fingerprints(ids:string[]){
    controller=new AbortController();const signal=controller.signal,request=++revision;
    busy='Checking file fingerprints';error='';progress={done:0,total:ids.length};
    try{
      const result=await fingerprintTracks(ids,signal,value=>{if(alive&&request===revision)progress=value;});
      if(!alive||request!==revision)return false;
      const fresh=new Map(hashes);for(const id of ids)fresh.delete(id);for(const [id,hash] of Object.entries(result.hashes))fresh.set(id,hash);hashes=fresh;
      notes=result.errors.slice(0,10).map(e=>(w.byId.get(e.id)?.title||'Unavailable track')+': '+e.message);
      notice=result.failed?result.failed+' source checks need attention. Unresolved references are retained.':'';
      return true;
    }catch(e){if(alive&&request===revision){if(signal.aborted)notice='Cancelled';else error=String(e);}return false;}
    finally{if(alive&&request===revision){busy='';controller=null;}}
  }
  async function verify(all=false){
    if(busy||!document)return;
    const ids=all?w.tracks.filter(t=>t.source.type==='Local').map(t=>t.id):[...new Set(matches.flatMap(m=>m.candidates.filter(t=>t.source.type==='Local').map(t=>t.id)))];
    if(await fingerprints(ids))assignMatches();
  }
  async function prepareExport(){
    if(busy||!list)return;const id=list.id,order=JSON.stringify(list.ids);error='';notice='';notes=[];
    try{
      const ids=list.ids.filter(id=>w.byId.get(id)?.source.type==='Local');
      if(native&&withHashes&&!await fingerprints(ids))return;
      if(!alive)return;
      const selected=w.session.playlists.find(p=>p.id===id);if(!selected||list?.id!==id||JSON.stringify(selected.ids)!==order)throw Error('Playlist changed; prepare export again');
      const value=capsuleForPlaylist(selected,w.tracks,w.snapshot(),native&&withHashes?hashes:new Map(),currentSound,withHashes);
      output=serializeCapsule(value);mode='export';
    }catch(e){if(alive)error=String(e);}
  }
  async function save(){
    if(busy||!output)return;busy='Saving capsule';error='';
    try{const name=parseCapsule(output).name;if(await saveCapsuleFile(name,output)&&alive)notice='Playlist capsule saved';}
    catch(e){if(alive)error=String(e);}finally{if(alive)busy='';}
  }
  async function commit(){
    if(busy||!document)return;busy='Saving playlist';error='';
    try{
      if(!savePending){
        const original=replaceId?w.session.playlists.find(p=>p.id===replaceId):undefined;
        if(replaceId&&!original)throw Error('Original playlist no longer exists');
        const next=prepareCapsuleImport(parseCapsule(serializeCapsule(document)),resolved,w.tracks,w.snapshot(),original?.id||crypto.randomUUID(),withBookmarks,original);
        w.session=next;savePending=true;
      }
      if(!await w.flush())throw Error('Playlist is in memory but could not be saved. Retry save.');
      if(alive){savePending=false;mode='';w.notify('Playlist saved · '+matched+' matched · '+(document.entries.length-matched)+' unresolved retained');}
    }catch(e){if(alive)error=String(e);}finally{if(alive)busy='';}
  }
  async function sound(){
    if(!native||busy||!document?.sound)return;busy='Saving sound profile';error='';
    try{await saveSoundProfile({id:'',name:document.name,...document.sound});if(alive){profileSaved=true;notice='Sound profile saved. Playback settings are unchanged.';}}
    catch(e){if(alive)error=String(e);}finally{if(alive)busy='';}
  }
</script>

<section class="playlist-transfer" aria-label="Portable playlists">
  <header><div><h3>Portable playlists</h3><p>References, bookmarks and sound recipes. Audio files and local paths stay out.</p></div>{#if mode}<button onclick={close} disabled={!!busy&&!controller}>Close transfer</button>{/if}</header>
  <div class="transfer-actions"><button disabled={!!busy||!native} onclick={read}>Import file</button><button disabled={!!busy} onclick={()=>morph(()=>{mode='import';document=null;raw='';error='';notice='';notes=[];savePending=false;replaceId='';})}>Paste capsule</button><button disabled={!!busy||!list} onclick={()=>morph(()=>{mode='export';output='';error='';notice='';notes=[];})}>Export playlist</button>{#if list?.capsule}<button disabled={!!busy} onclick={reviewSaved}>Resolve saved references</button>{/if}</div>
  {#if mode==='import'}
    <div class="transfer-body"><label>Playlist capsule JSON<textarea aria-label="Playlist capsule JSON" maxlength={capsuleLimit} value={raw} disabled={!!busy||savePending} oninput={e=>{raw=e.currentTarget.value;document=null;matches=[];resolved=[];}} placeholder="Paste a Tracksy playlist capsule"></textarea></label><button disabled={!!busy||savePending||!raw.trim()} onclick={()=>review()}>Review references</button>
      {#if document}
        <header class="review-heading"><div><h4>{document.name}</h4><p>{matched} matched · {document.entries.length-matched} unresolved · No playback changes</p></div><strong>{document.entries.length} tracks</strong></header>
        {#if native&&document.entries.some(e=>!!e.sha256)}<div class="transfer-actions"><button disabled={!!busy||savePending} onclick={()=>verify()}>Verify suggested files</button><button disabled={!!busy||savePending} onclick={()=>verify(true)}>Search entire collection</button><small>Checks run off the audio thread and can be cancelled.</small></div>{/if}
        <ol class="reference-list" start={page*25+1}>{#each document.entries.slice(page*25,page*25+25) as entry,j}
          {@const i=page*25+j}{@const chosen=resolved[i]?w.byId.get(resolved[i]!):null}
          <li><div class="reference-summary"><span class="reference-index">{String(i+1).padStart(2,'0')}</span><div><strong>{entry.title}</strong><small>{entry.artist} · {entry.album} · {formatTime(entry.duration_ms)}</small><small class:matched={!!chosen}>{chosen?'→ '+chosen.title+' · '+chosen.artist:reasons[matches[i]?.reason||'missing']}</small></div><button disabled={!!busy||savePending} aria-expanded={expanded===i} onclick={()=>{expanded=expanded===i?-1:i;query='';}}>Choose track</button>{#if chosen}<button disabled={!!busy||savePending} aria-label={'Leave '+entry.title+' unresolved'} onclick={()=>choose(i,null)}>Clear</button>{/if}</div>
            {#if expanded===i}<div class="reference-options"><p>{reasons[matches[i]?.reason||'missing']}{matches[i]?.total>1?' · '+matches[i].total+' candidates':''}. Metadata suggestions require your choice.</p>{#each matches[i]?.candidates||[] as t}<button disabled={resolved.some((id,index)=>index!==i&&id===t.id)} onclick={()=>choose(i,t.id)}>{t.title} · {t.artist} · {t.album}</button>{/each}<label>Search collection<input aria-label={'Search match for '+entry.title} bind:value={query} maxlength="300" placeholder="Title, artist or album"/></label>{#each searchResults as t}<button disabled={resolved.some((id,index)=>index!==i&&id===t.id)} onclick={()=>choose(i,t.id)}>{t.title} · {t.artist} · {t.album}</button>{/each}{#if query}<small>First eight matches. Refine the search if needed.</small>{/if}</div>{/if}
          </li>
        {/each}</ol>
        {#if pages>1}<nav class="transfer-pages" aria-label="Capsule pages"><button disabled={page===0||!!busy} onclick={()=>{page--;expanded=-1;}}>Previous</button><span>{page+1} / {pages}</span><button disabled={page+1>=pages||!!busy} onclick={()=>{page++;expanded=-1;}}>Next</button></nav>{/if}
        <div class="transfer-footer"><label><input type="checkbox" bind:checked={withBookmarks} disabled={!!busy||savePending}/>Import bookmarks</label><button class="primary" disabled={!!busy} onclick={commit}>{savePending?'Retry save':replaceId?'Update playlist':'Create playlist'}</button></div>
        <p>Unresolved entries are kept for later matching. Existing bookmarks and music files are preserved.</p>
        {#if document.sound}<div class="capsule-sound"><span>Included sound recipe · EQ {document.sound.processing.enabled?'on':'off'} · Crossfade {document.sound.mix.enabled?document.sound.mix.seconds+'s':'off'}</span><button disabled={!native||!!busy||profileSaved} onclick={sound}>{profileSaved?'Profile saved':'Save included sound profile'}</button></div>{/if}
      {/if}
    </div>
  {:else if mode==='export'}
    <div class="transfer-body"><p>{list?.name||'Select a playlist'} · Saved recipes are retained.</p><div class="export-options"><label><input type="checkbox" bind:checked={withHashes} disabled={!native||!!busy}/>Include file fingerprints</label><label><input type="checkbox" bind:checked={currentSound} disabled={!!busy}/>Use current sound settings</label></div><button disabled={!list||!!busy} onclick={prepareExport}>Prepare export</button>{#if output}<label>Export preview<textarea aria-label="Export preview" readonly value={output}></textarea></label><button disabled={!native||!!busy} onclick={save}>Save capsule file</button>{#if !native}<small>Saving files is available in the desktop app.</small>{/if}{/if}</div>
  {/if}
  {#if busy}<div class="transfer-progress" role="status"><span>{busy}{controller?' · '+progress.done+' / '+progress.total:''}</span>{#if controller}<progress value={progress.done} max={Math.max(1,progress.total)}></progress><button onclick={stop}>Cancel check</button>{/if}</div>{/if}
  {#if error}<p role="alert">{error}</p>{/if}{#if notice}<p class="transfer-notice" role="status">{notice}</p>{/if}
  {#if notes.length}<details><summary>Source check notes</summary>{#each notes as note}<p>{note}</p>{/each}</details>{/if}
</section>

<style>
  .playlist-transfer{margin-top:24px;padding-top:24px;border-top:1px solid #ffffff12}.playlist-transfer>header,.review-heading{display:flex;align-items:center;justify-content:space-between;gap:20px}.playlist-transfer h3{font-size:17px;margin:0}.playlist-transfer p{font-size:11px;color:#91a0b4;line-height:1.7;margin:8px 0}.playlist-transfer button{min-height:44px;padding:8px 12px;font-size:11px;border:1px solid #ffffff12;border-radius:8px}.playlist-transfer button:disabled{opacity:.35}.transfer-actions{display:flex;align-items:center;gap:8px;flex-wrap:wrap;margin:16px 0}.transfer-actions small,.playlist-transfer small{font-size:10px;color:#91a0b4}
  .transfer-body{padding:20px 0;animation:transfer-in .2s ease-out}.transfer-body>label,.reference-options label{display:block;font-size:11px;color:#a3aec0;margin:14px 0}.transfer-body textarea{display:block;width:100%;height:130px;resize:vertical;background:#ffffff03;border:1px solid #ffffff14;border-radius:8px;color:#c3cbd8;font:11px/1.7 ui-monospace,monospace;padding:12px;margin:8px 0}.review-heading{margin:24px 0 12px}.review-heading h4{font-size:22px;margin:0;overflow-wrap:anywhere}.review-heading>strong{font-size:11px;white-space:nowrap;color:var(--accent);font-weight:450}
  .reference-list{list-style:none;padding:0;margin:0}.reference-list>li{border-bottom:1px solid #ffffff09}.reference-summary{display:flex;align-items:center;gap:12px;min-height:76px;padding:12px 0}.reference-index{color:#728198;font-size:10px}.reference-summary>div{flex:1;min-width:0}.reference-summary strong,.reference-summary small{display:block;overflow-wrap:anywhere}.reference-summary strong{font-size:13px;font-weight:500}.reference-summary small{margin-top:4px}.reference-summary small.matched{color:var(--accent)}.reference-summary>button{flex:none}
  .reference-options{padding:10px 20px 18px;border-left:2px solid var(--accent);margin-bottom:16px;background:#ffffff02}.reference-options>button{display:flex;width:100%;justify-content:flex-start;text-align:left;margin:5px 0;overflow-wrap:anywhere}.reference-options input{display:block;width:100%;min-height:40px;background:#ffffff04;border:1px solid #ffffff14;border-radius:7px;padding:8px 12px;margin-top:8px;font-size:12px;color:#d4d9e2}.transfer-footer,.transfer-pages,.capsule-sound,.export-options,.transfer-progress{display:flex;align-items:center;gap:16px;flex-wrap:wrap;margin:16px 0}.transfer-footer{justify-content:space-between}.transfer-footer label,.export-options label{display:flex;align-items:center;gap:8px;font-size:11px;color:#a3aec0}.transfer-pages{justify-content:flex-end;font-size:11px;color:#9caabd}.capsule-sound{border-top:1px solid #ffffff0b;padding-top:12px;font-size:11px;color:#a3aec0}.transfer-progress{font-size:11px;color:var(--accent)}.transfer-progress progress{height:4px;accent-color:var(--accent);flex:1;min-width:100px}.playlist-transfer [role=alert]{color:#f1a4b1}.playlist-transfer .transfer-notice{color:var(--accent)}details{margin-top:12px;color:#91a0b4;font-size:11px}summary{cursor:pointer;min-height:44px;display:flex;align-items:center}@keyframes transfer-in{from{opacity:0;transform:translateY(5px)}to{opacity:1;transform:none}}@media(prefers-reduced-motion:reduce){.transfer-body{animation:none}}@media(max-width:850px){.reference-summary{flex-wrap:wrap}.reference-summary>div{min-width:calc(100% - 45px)}.reference-summary>button{margin-left:22px}.review-heading{align-items:flex-start}}
</style>
