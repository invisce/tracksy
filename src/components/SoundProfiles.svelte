<script lang="ts">
  import {onMount} from 'svelte';
  import type {Workspace} from '../lib/workspace.svelte';
  import {restoreSession} from '../lib/model';
  import {native,soundProfiles,saveSoundProfile,bindSoundProfile,deleteSoundProfile,type SoundProfile,type SoundBinding} from '../lib/client';
  let {w}:{w:Workspace}=$props();
  let profiles=$state<SoundProfile[]>([]),bindings=$state<SoundBinding[]>([]),device=$state(''),name=$state(''),selected=$state(''),busy=$state(false);
  let profile=$derived(profiles.find(p=>p.id===selected));
  let album=$derived(w.selected?w.selected.artist+'\0'+w.selected.album:'');
  const storage='tracksy-preview-sound-profiles';
  async function refresh(){try{if(native){const result=await soundProfiles();profiles=result.profiles;bindings=result.bindings;device=result.device;}else{try{const saved=JSON.parse(localStorage.getItem(storage)||'[]');profiles=Array.isArray(saved)?saved.filter(p=>p&&typeof p.id==='string'&&typeof p.name==='string').slice(0,100).map(p=>{const sound=restoreSession({version:1,processing:p.processing,mix:p.mix});return {id:p.id,name:p.name.slice(0,80),processing:sound.processing,mix:sound.mix};}):[];}catch{profiles=[];}}}catch(e){w.notify('Sound profiles: '+e);}}
  onMount(()=>{void refresh();if(native){const timer=setInterval(refresh,5000);return()=>clearInterval(timer);}});
  async function save(){if(!name.trim()||w.soundPending)return;busy=true;try{const p:SoundProfile={id:'',name:name.trim(),processing:$state.snapshot(w.session.processing),mix:$state.snapshot(w.session.mix)};const saved=native?await saveSoundProfile(p):{...p,id:crypto.randomUUID()};profiles=[...profiles,saved];selected=saved.id;name='';if(!native)localStorage.setItem(storage,JSON.stringify(profiles));w.notify('Sound profile saved');}catch(e){w.notify('Profile could not be saved: '+e);}finally{busy=false;}}
  async function bind(kind:SoundBinding['kind'],target:string){if(!profile||!target)return;try{const existing=bindings.find(b=>b.kind===kind&&b.target===target);await bindSoundProfile({kind,target,profile:existing?.profile===selected?'':selected});await refresh();}catch(e){w.notify('Profile binding: '+e);}}
  async function remove(){if(!profile)return;try{if(native)await deleteSoundProfile(profile.id);profiles=profiles.filter(p=>p.id!==selected);if(!native)localStorage.setItem(storage,JSON.stringify(profiles));selected='';await refresh();}catch(e){w.notify('Profile could not be removed: '+e);}}
</script>
<section class="sound-profiles" aria-label="Sound profiles"><div class="profile-title"><h3>Sound profiles</h3><p>Save processing and overlap settings. {native?'Playlist bindings take priority, then album, then output device.':'Profiles in this browser are design previews.'}</p></div>
  <form onsubmit={e=>{e.preventDefault();save();}}><input aria-label="Sound profile name" placeholder="Name this sound…" maxlength="80" bind:value={name}/><button class="primary" disabled={busy||w.soundPending||!name.trim()||profiles.length>=100}>{w.soundPending?'Applying sound…':'Save sound'}</button></form>
  {#if profiles.length}<div class="profile-list">{#each profiles as p}<button aria-pressed={selected===p.id} onclick={()=>selected=p.id}>{p.name}</button>{/each}</div>{/if}
  {#if profile}<div class="profile-actions"><button onclick={async()=>{if(await w.setProcessing($state.snapshot(profile!.processing)))await w.setMix($state.snapshot(profile!.mix));}}>Apply {profile.name}</button>{#if native}{#each [{kind:'album' as const,target:album,label:'This album'},{kind:'playlist' as const,target:w.session.activeCrate,label:'This crate'},{kind:'device' as const,target:device==='Headless output'?'':device,label:'This output'}] as b}<button disabled={!b.target} aria-pressed={bindings.some(s=>s.kind===b.kind&&s.target===b.target&&s.profile===selected)} onclick={()=>bind(b.kind,b.target)}>{b.label}</button>{/each}{/if}<button class="remove-profile" onclick={remove}>Delete</button></div>{/if}
  {#if device}<small>Output · {device==='Headless output'?'No audio device':device}</small>{/if}
</section>
<style>
.sound-profiles{padding:24px 8px;border-top:1px solid #ffffff0d}.profile-title h3{font-size:23px;margin:0 0 8px}.profile-title p{font-size:12px;color:#8999ad}.sound-profiles form{display:flex;gap:10px;max-width:470px;margin:20px 0}.sound-profiles input{min-width:0;flex:1;background:#161b22;border:1px solid #ffffff18;border-radius:12px;padding:12px;color:inherit}.sound-profiles button{border:1px solid #ffffff12;border-radius:12px;padding:10px 16px}.profile-list,.profile-actions{display:flex;gap:8px;flex-wrap:wrap;margin:14px 0}.profile-list button[aria-pressed=true],.profile-actions button[aria-pressed=true]{color:var(--accent);background:rgb(var(--accent-rgb,255 183 197) / 0.07843);border-color:rgb(var(--accent-rgb,255 183 197) / 0.18824)}.profile-actions .remove-profile{margin-left:auto;color:#8795a7}.sound-profiles small{font-size:11px;color:#8290a3}
</style>
