import {restoreSession,type Bookmark,type Crate,type Mix,type Processing,type Session,type Track} from './model';

export const capsuleLimit=2_000_000;
export interface CapsuleEntry {title:string;artist:string;album:string;duration_ms:number;libraryId?:string;spotifyUri?:string;sha256?:string;bookmarks:Bookmark[]}
export interface Capsule {format:'tracksy-playlist';version:1;name:string;entries:CapsuleEntry[];sound?:{processing:Processing;mix:Mix}}
export interface CapsuleMatch {candidates:Track[];total:number;reason:'fingerprint'|'spotify'|'library'|'metadata'|'missing'}
function object(value:unknown,label:string):Record<string,unknown>{if(!value||typeof value!=='object'||Array.isArray(value))throw Error('Invalid '+label);return value as Record<string,unknown>;}
function text(value:unknown,label:string,max:number,min=0){if(typeof value!=='string'||value.length<min||value.length>max||value.includes('\0'))throw Error('Invalid '+label);return value;}
function number(value:unknown,label:string,max=1e10){if(typeof value!=='number'||!Number.isFinite(value)||value<0||value>max)throw Error('Invalid '+label);return value;}
export function parseCapsule(input:string):Capsule{
  if(input.length>capsuleLimit||new TextEncoder().encode(input).length>capsuleLimit)throw Error('Playlist capsule exceeds 2 MB');
  let parsed:unknown;try{parsed=JSON.parse(input);}catch{throw Error('Playlist capsule is not valid JSON');}
  const v=object(parsed,'playlist capsule');
  if(v.format!=='tracksy-playlist'||v.version!==1)throw Error('Unsupported playlist capsule version');
  if(!Array.isArray(v.entries)||v.entries.length>10000)throw Error('A capsule supports at most 10,000 tracks');
  const entries=v.entries.map((value,index):CapsuleEntry=>{
    const e=object(value,'track '+(index+1));
    const duration=number(e.duration_ms,'track duration');
    const bookmarks=e.bookmarks===undefined?[]:e.bookmarks;
    if(!Array.isArray(bookmarks)||bookmarks.length>100)throw Error('A track supports at most 100 bookmarks');
    const entry:CapsuleEntry={title:text(e.title,'track title',300,1),artist:text(e.artist,'artist',300),album:text(e.album,'album',300),duration_ms:duration,
      bookmarks:bookmarks.map(value=>{const b=object(value,'bookmark');return {position:number(b.position,'bookmark position',duration||1e10),name:text(b.name,'bookmark name',120),note:text(b.note,'bookmark note',1000)};})};
    if(e.libraryId!==undefined)entry.libraryId=text(e.libraryId,'library reference',200,1);
    if(e.spotifyUri!==undefined){entry.spotifyUri=text(e.spotifyUri,'Spotify reference',200,1);if(!/^spotify:track:[a-zA-Z0-9_-]+$/.test(entry.spotifyUri))throw Error('Invalid Spotify reference');}
    if(e.sha256!==undefined){entry.sha256=text(e.sha256,'file fingerprint',64,64).toLowerCase();if(!/^[a-f0-9]{64}$/.test(entry.sha256))throw Error('Invalid file fingerprint');}
    if(entry.spotifyUri&&entry.sha256)throw Error('A track cannot combine a Spotify reference and local file fingerprint');
    return entry;
  });
  const name=text(v.name,'playlist name',80,1).trim();if(!name)throw Error('Name the playlist');
  const capsule:Capsule={format:'tracksy-playlist',version:1,name,entries};
  if(v.sound!==undefined){
    const s=object(v.sound,'sound recipe'),processing=object(s.processing,'processing'),mix=object(s.mix,'mix');
    const normalized=restoreSession({version:1,processing,mix});
    for(const [key,value] of Object.entries(normalized.processing))if(JSON.stringify(processing[key])!==JSON.stringify(value))throw Error('Invalid sound recipe: '+key);
    for(const [key,value] of Object.entries(normalized.mix))if(JSON.stringify(mix[key])!==JSON.stringify(value))throw Error('Invalid sound recipe: '+key);
    capsule.sound={processing:normalized.processing,mix:normalized.mix};
  }
  return capsule;
}
export function serializeCapsule(capsule:Capsule){const value=JSON.stringify(capsule,null,2)+'\n';parseCapsule(value);return value;}
const normalized=(text:string)=>text.normalize('NFKC').trim().toLowerCase().replace(/\s+/g,' ');
const signature=(t:Pick<Track,'title'|'artist'|'album'>)=>JSON.stringify([normalized(t.title),normalized(t.artist),normalized(t.album)]);
export function matchCapsule(capsule:Capsule,tracks:Track[],hashes:Map<string,string>=new Map()):CapsuleMatch[]{
  const ids=new Map(tracks.map(t=>[t.id,t])),files=new Map<string,Track[]>(),uris=new Map<string,Track[]>(),metadata=new Map<string,Track[]>();
  function add(index:Map<string,Track[]>,key:string,track:Track){const group=index.get(key);if(group)group.push(track);else index.set(key,[track]);}
  for(const t of tracks){add(metadata,signature(t),t);const hash=hashes.get(t.id);if(hash)add(files,hash.toLowerCase(),t);if(t.source.type==='Spotify')add(uris,t.source.data.uri,t);}
  for(const group of metadata.values())group.sort((a,b)=>a.duration_ms-b.duration_ms||a.id.localeCompare(b.id));
  const result=(candidates:Track[],reason:CapsuleMatch['reason']):CapsuleMatch=>({candidates:candidates.slice(0,20),total:candidates.length,reason:candidates.length?reason:'missing'});
  return capsule.entries.map(e=>{
    const file=e.sha256?files.get(e.sha256):undefined;if(file?.length)return result(file,'fingerprint');
    const uri=e.spotifyUri?uris.get(e.spotifyUri):undefined;if(uri?.length)return result(uri,'spotify');
    const same=e.libraryId&&ids.get(e.libraryId);
    if(same&&signature(same)===signature(e)&&Math.abs(same.duration_ms-e.duration_ms)<=1000&&(!e.sha256||!hashes.has(same.id)||hashes.get(same.id)?.toLowerCase()===e.sha256))return result([same],'library');
    const group=metadata.get(signature(e))||[];
    const bound=(value:number,inclusive=false)=>{let low=0,high=group.length;while(low<high){const mid=(low+high)>>>1;if(group[mid].duration_ms<value||(inclusive&&group[mid].duration_ms===value))low=mid+1;else high=mid;}return low;};
    const start=bound(e.duration_ms-1000),end=bound(e.duration_ms+1000,true);
    return {candidates:group.slice(start,Math.min(end,start+20)),total:end-start,reason:end>start?'metadata':'missing'};
  });
}
export function capsuleForPlaylist(list:Crate,tracks:Track[],session:Session,hashes:Map<string,string>,currentSound=false,includeHashes=true):Capsule{
  const stored=list.capsule?parseCapsule(list.capsule):null,byId=new Map(tracks.map(t=>[t.id,t]));
  const entries=list.ids.map(id=>{
    const t=byId.get(id);
    if(!t){
      const prefix='capsule:'+list.id+':';
      const index=id.startsWith(prefix)?Number(id.slice(prefix.length)):-1;
      const original=Number.isInteger(index)&&index>=0?stored?.entries[index]:stored?.entries.find(e=>e.libraryId===id);
      if(!original)throw Error('Missing track metadata: '+id);
      return original;
    }
    const entry:CapsuleEntry={libraryId:t.id,title:t.title,artist:t.artist,album:t.album,duration_ms:t.duration_ms,
      bookmarks:(session.bookmarks[t.id]||[]).map((position,i)=>session.bookmarkDetails[t.id]?.[i]||{position,name:'Bookmark '+(i+1),note:''})};
    if(t.source.type==='Spotify')entry.spotifyUri=t.source.data.uri;
    else if(hashes.has(t.id))entry.sha256=hashes.get(t.id);
    return entry;
  });
  if(!includeHashes)for(const entry of entries)delete entry.sha256;
  const sound=currentSound?{processing:session.processing,mix:session.mix}:stored?.sound;
  return parseCapsule(JSON.stringify({format:'tracksy-playlist',version:1,name:list.name,entries,...(sound?{sound}:{})}));
}
export function prepareCapsuleImport(capsule:Capsule,resolved:(string|null)[],tracks:Track[],session:Session,id:string,bookmarks=true,replace?:Crate){
  if(resolved.length!==capsule.entries.length)throw Error('Review every capsule entry');
  if(!replace&&session.playlists.length>=100)throw Error('You can keep up to 100 playlists');
  const byId=new Map(tracks.map(t=>[t.id,t]));
  const pins:Session['bookmarks']=Object.assign(Object.create(null),session.bookmarks),details:Session['bookmarkDetails']=Object.assign(Object.create(null),session.bookmarkDetails);
  const ids=resolved.map((match,index)=>{
    if(!match)return 'capsule:'+id+':'+index;
    const track=byId.get(match);if(!track)throw Error('A selected track is no longer in your library');
    if(bookmarks){
      const existing=(pins[match]||[]).map((position,i)=>details[match]?.[i]||{position,name:'Bookmark '+(i+1),note:''});
      const merged=[...existing];
      for(const pin of capsule.entries[index].bookmarks){
        if(track.duration_ms>0&&pin.position>track.duration_ms)throw Error('Bookmark exceeds the selected recording: '+track.title);
        if(!merged.some(b=>b.position===pin.position&&b.name===pin.name&&b.note===pin.note))merged.push({...pin});
      }
      if(merged.length>100)throw Error('More than 100 bookmarks for '+track.title+'; import without bookmarks or remove existing ones');
      pins[match]=merged.map(b=>b.position);details[match]=merged;
    }
    return match;
  });
  if(new Set(ids).size!==ids.length)throw Error('Select a different recording or leave unresolved: playlists cannot contain duplicate track references');
  const playlist:Crate={id,name:capsule.name,ids,capsule:serializeCapsule(capsule)};
  const playlists=replace?session.playlists.map(p=>p.id===replace.id?playlist:p):[...session.playlists,playlist];
  const next={...session,playlists,bookmarks:pins,bookmarkDetails:details,activeCrate:id,source:'all',scroll:0};
  if(new TextEncoder().encode(JSON.stringify(next)).length>8_000_000)throw Error('Workspace is too large to keep this capsule');
  return next;
}
