import { native, readLyricsCache, saveLyricsCache } from './client';
import { previewLyrics, recordLyrics, type Lyrics, type LyricsRecord } from './lyrics';
import type { Track } from './model';
const memory = new Map<string,Lyrics>();
let pending = Promise.resolve(), nextRequest = 0;
export const lyricsKey = (track: Track) => JSON.stringify([track.title.trim().toLowerCase(),track.artist.trim().toLowerCase(),track.album.trim().toLowerCase(),Math.round(track.duration_ms/1000)]);
function delay(ms: number, signal: AbortSignal) {
  return new Promise<void>((resolve,reject)=>{
    signal.throwIfAborted();
    const done = () => { signal.removeEventListener('abort',abort);resolve(); };
    const timer = setTimeout(done,Math.max(0,ms));
    const abort = () => { clearTimeout(timer);signal.removeEventListener('abort',abort);reject(signal.reason); };
    signal.addEventListener('abort',abort,{once:true});
  });
}
export async function fetchLyricsRecord(track: Track, signal: AbortSignal): Promise<LyricsRecord|null> {
  const before = pending; let release = () => {};
  pending = new Promise<void>(resolve=>release=resolve);
  try {
    await before;
    do { await delay(Math.min(60000,nextRequest-Date.now()),signal); } while (Date.now()<nextRequest);
    const url = new URL('https://lrclib.net/api/get');
    url.searchParams.set('track_name',track.title);url.searchParams.set('artist_name',track.artist);
    if (track.album.trim()) url.searchParams.set('album_name',track.album);
    if (track.duration_ms >= 1000 && track.duration_ms <= 3600000) url.searchParams.set('duration',String(Math.round(track.duration_ms/1000)));
    const response = await fetch(url,{headers:{'Lrclib-Client':'Tracksy/0.3.0 (desktop music player)'},signal:AbortSignal.any([signal,AbortSignal.timeout(12000)])});
    if (response.status === 429 || response.status === 503) {
      const retry = response.headers.get('Retry-After') || '60';
      const at = /^\d+(\.\d+)?$/.test(retry) ? Date.now()+Number(retry)*1000 : Date.parse(retry);
      nextRequest = Math.max(nextRequest,Number.isFinite(at)?at:Date.now()+60000);
      throw new Error('Lyrics service is busy. Try again later.');
    }
    if (response.status === 404) return null;
    if (!response.ok) throw new Error('Lyrics could not be retrieved. Try again.');
    if (!response.headers.get('Content-Type')?.includes('application/json')) throw new Error('The lyrics service returned an unexpected response.');
    let size=0;const chunks:Uint8Array[]=[];const reader=response.body?.getReader();
    if (!reader) throw new Error('The lyrics response was empty.');
    try { while (true) { const {done,value}=await reader.read();if(done)break;size+=value.byteLength;if(size>1_000_000)throw new Error('The lyrics response is too large.');chunks.push(value); } }
    finally { await reader.cancel(); }
    const bytes=new Uint8Array(size);let at=0;for(const chunk of chunks){bytes.set(chunk,at);at+=chunk.length;}
    const data=JSON.parse(new TextDecoder().decode(bytes));
    if (!data || typeof data !== 'object' || Array.isArray(data)) throw new Error('The lyrics response was invalid.');
    return {instrumental:data.instrumental === true,syncedLyrics:typeof data.syncedLyrics==='string'?data.syncedLyrics:null,plainLyrics:typeof data.plainLyrics==='string'?data.plainLyrics:null,lyricsfile:typeof data.lyricsfile==='string'?data.lyricsfile:null};
  } finally { nextRequest=Math.max(nextRequest,Date.now()+300);release(); }
}
export async function loadLyrics(track: Track, signal: AbortSignal, embedded?:LyricsRecord|null): Promise<Lyrics> {
  signal.throwIfAborted();
  if (embedded) {
    const local=recordLyrics(embedded,track.duration_ms);
    if(local.status!=='missing')return {...local,source:'Embedded lyrics'};
  }
  if (!native) return previewLyrics;
  const key=lyricsKey(track), hit=memory.get(key);if(hit)return {...hit,cached:true};
  if (!track.title.trim() || !track.artist.trim() || key.length>2048) return {status:'missing',lines:[],message:'Add a track title and artist to find lyrics.'};
  let cached: LyricsRecord|null=null;
  try { cached=await readLyricsCache(key); } catch { /* Network lookup still works when the cache cannot be read. */ }
  signal.throwIfAborted();
  if (cached) return {...recordLyrics(cached,track.duration_ms),source:'LRCLIB',cached:true};
  const record=await fetchLyricsRecord(track,signal);signal.throwIfAborted();
  const result: Lyrics={...(record?recordLyrics(record,track.duration_ms):{status:'missing' as const,lines:[]}),source:'LRCLIB'};
  if (record && result.status!=='missing') {
    try { await saveLyricsCache(key,record); } catch { result.message='Lyrics loaded; offline cache could not be saved.'; }
    memory.set(key,result);if(memory.size>128)memory.delete(memory.keys().next().value!);
  }
  return result;
}
