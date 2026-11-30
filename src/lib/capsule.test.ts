import {expect,it} from 'vitest';
import {capsuleForPlaylist,parseCapsule,serializeCapsule,matchCapsule,prepareCapsuleImport,type Capsule} from './capsule';
import {defaults,restoreSession,type Track} from './model';
import {demoTracks} from './demo';
const track=demoTracks()[2],hash='ab'.repeat(32);
function capsule():Capsule{return {format:'tracksy-playlist',version:1,name:'Night',entries:[{title:track.title,artist:track.artist,album:track.album,duration_ms:track.duration_ms,libraryId:track.id,sha256:hash,bookmarks:[{position:1000,name:'Entry',note:'Quiet opening'}]}]};}
it('exports only portable references, cues and explicitly selected sound settings',()=>{
  const session=structuredClone(defaults);session.bookmarks[track.id]=[1000];session.bookmarkDetails[track.id]=[{position:1000,name:'Cue',note:'Verse'}];
  const local:Track={...track,artwork_url:'C:/Private/cover.png',source:{type:'Local',data:{path:'C:/Private/audio.flac'}}};
  const result=capsuleForPlaylist({id:'night',name:'Night',ids:[local.id]},[local],session,new Map([[local.id,hash]]),true);
  const serialized=serializeCapsule(result);
  expect(serialized).not.toContain('C:/Private');expect(serialized).not.toContain('artwork_url');
  expect(result.entries[0].sha256).toBe(hash);expect(result.entries[0].bookmarks).toEqual(session.bookmarkDetails[track.id]);
  expect(result.sound?.processing).toEqual(session.processing);
});
it('rejects oversized, unsupported and unsafe recipe or cue values before importing',()=>{
  expect(()=>parseCapsule(' '.repeat(2_000_001))).toThrow('2 MB');
  expect(()=>parseCapsule('{')).toThrow('valid JSON');
  expect(()=>parseCapsule(JSON.stringify({...capsule(),version:2}))).toThrow('version');
  const wrong=capsule();wrong.entries[0].bookmarks[0].position=track.duration_ms+1;
  expect(()=>parseCapsule(JSON.stringify(wrong))).toThrow('bookmark position');
  wrong.entries[0].bookmarks=[];wrong.sound={processing:{...defaults.processing,preamp:99},mix:defaults.mix};
  expect(()=>parseCapsule(JSON.stringify(wrong))).toThrow('preamp');
  const combined=capsule();combined.entries[0].spotifyUri='spotify:track:abc';
  expect(()=>parseCapsule(JSON.stringify(combined))).toThrow('cannot combine');
});
it('distinguishes fingerprints, same-library references and uncertain metadata matches',()=>{
  const changed={...track,id:'other-library'};
  expect(matchCapsule(capsule(),[changed],new Map([[changed.id,hash]]))[0].reason).toBe('fingerprint');
  expect(matchCapsule(capsule(),[track])[0].reason).toBe('library');
  const mismatch=matchCapsule(capsule(),[track],new Map([[track.id,'cd'.repeat(32)]]))[0];
  expect(mismatch.reason).toBe('metadata');
  expect(matchCapsule(capsule(),[changed])[0].reason).toBe('metadata');
  const differentEdition={...changed,album:'Other master'};
  expect(matchCapsule(capsule(),[differentEdition])[0].reason).toBe('missing');
});
it('retains unresolved references and recipes through workspace restoration and re-export',()=>{
  const source=capsule();source.sound={processing:structuredClone(defaults.processing),mix:{...defaults.mix}};
  const session=structuredClone(defaults);session.queue=[track.id];session.position=42000;
  const next=prepareCapsuleImport(source,[null],[track],session,'imported');
  expect(next.queue).toEqual(session.queue);expect(next.position).toBe(42000);expect(next.processing).toEqual(session.processing);
  const restored=restoreSession(JSON.parse(JSON.stringify(next)));
  const exported=capsuleForPlaylist(restored.playlists[0],[],restored,new Map());
  expect(exported.entries).toEqual(source.entries);expect(exported.sound).toEqual(source.sound);
  const privateExport=capsuleForPlaylist(restored.playlists[0],[],restored,new Map(),false,false);
  expect(privateExport.entries[0].sha256).toBeUndefined();expect(JSON.parse(restored.playlists[0].capsule!).entries[0].sha256).toBe(hash);
});
it('merges distinct cue notes without overwriting existing pins or mutating on failure',()=>{
  const session=structuredClone(defaults);session.bookmarks[track.id]=[1000];session.bookmarkDetails[track.id]=[{position:1000,name:'Existing',note:'Keep'}];
  const imported=prepareCapsuleImport(capsule(),[track.id],[track],session,'new');
  expect(imported.bookmarkDetails[track.id]).toHaveLength(2);expect(session.bookmarkDetails[track.id]).toHaveLength(1);
  expect(()=>prepareCapsuleImport(capsule(),['gone'],[track],session,'new')).toThrow('no longer');
  const repeated=capsule();repeated.entries.push(repeated.entries[0]);
  expect(()=>prepareCapsuleImport(repeated,[track.id,track.id],[track],session,'new')).toThrow('duplicate');
  expect(session.playlists).toHaveLength(0);
});
it('bounds candidate output for a large ambiguous collection',()=>{
  const tracks=Array.from({length:10000},(_,i)=>({...track,id:'copy-'+i}));
  const c=capsule();c.entries[0].libraryId=undefined;c.entries=Array.from({length:10000},()=>c.entries[0]);
  const matches=matchCapsule(c,tracks);
  expect(matches).toHaveLength(10000);expect(matches[0].total).toBe(10000);expect(matches[0].candidates).toHaveLength(20);
});
