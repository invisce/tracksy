import { expect,it,vi } from 'vitest';
vi.mock('./client',()=>({native:true,readLyricsCache:vi.fn(),saveLyricsCache:vi.fn()}));
import { readLyricsCache,saveLyricsCache } from './client';
import { fetchLyricsRecord,loadLyrics,lyricsKey } from './lyrics-client';
import { demoTracks } from './demo';
const tracks=demoTracks();
it('uses embedded timed or plain lyrics before remote caches or network lookup',async()=>{
  const request=vi.fn();vi.stubGlobal('fetch',request);vi.mocked(readLyricsCache).mockClear();
  const local=await loadLyrics({...tracks[0],artist:''},new AbortController().signal,{syncedLyrics:'[00:01.00]Words inside the file',plainLyrics:'Local fallback'});
  expect(local).toMatchObject({status:'synced',source:'Embedded lyrics'});
  expect(local.lines[0].text).toBe('Words inside the file');
  expect(await loadLyrics(tracks[1],new AbortController().signal,{plainLyrics:'Untimed embedded words'})).toMatchObject({status:'plain',source:'Embedded lyrics'});
  expect(readLyricsCache).not.toHaveBeenCalled();expect(request).not.toHaveBeenCalled();
});
it('uses cached lyrics without contacting the service and keys by recording signature',async()=>{
  const request=vi.fn();vi.stubGlobal('fetch',request);
  vi.mocked(readLyricsCache).mockResolvedValueOnce({instrumental:false,syncedLyrics:'[00:01.00]Offline words'});
  expect(await loadLyrics(tracks[0],new AbortController().signal)).toMatchObject({status:'synced',cached:true,source:'LRCLIB'});
  expect(request).not.toHaveBeenCalled();expect(lyricsKey({...tracks[0],duration_ms:9999})).not.toBe(lyricsKey(tracks[0]));
});
it('queries the exact signature, saves successful results, and reuses them in memory',async()=>{
  vi.mocked(readLyricsCache).mockResolvedValue(null);vi.mocked(saveLyricsCache).mockResolvedValue(undefined);
  const request=vi.fn().mockResolvedValue(new Response(JSON.stringify({instrumental:false,syncedLyrics:'[00:01.00]Network words'}),{headers:{'Content-Type':'application/json'}}));vi.stubGlobal('fetch',request);
  const lyrics=await loadLyrics(tracks[1],new AbortController().signal);
  expect(lyrics.status).toBe('synced');expect(saveLyricsCache).toHaveBeenCalledWith(lyricsKey(tracks[1]),expect.objectContaining({syncedLyrics:'[00:01.00]Network words'}));
  const url=request.mock.calls[0][0] as URL;expect(url.origin).toBe('https://lrclib.net');expect(url.searchParams.get('duration')).toBe('246');
  await loadLyrics(tracks[1],new AbortController().signal);expect(request).toHaveBeenCalledOnce();
  expect(await loadLyrics(tracks[1],new AbortController().signal,{plainLyrics:'Words added to the audio file'})).toMatchObject({status:'plain',source:'Embedded lyrics',plain:'Words added to the audio file'});
  expect(request).toHaveBeenCalledOnce();
});
it('handles missing records, HTML errors and malformed JSON without caching failures',async()=>{
  const request=vi.fn().mockResolvedValueOnce(new Response('',{status:404})).mockResolvedValueOnce(new Response('not json',{headers:{'Content-Type':'text/html'}})).mockResolvedValueOnce(new Response('{',{headers:{'Content-Type':'application/json'}}));vi.stubGlobal('fetch',request);
  expect(await fetchLyricsRecord(tracks[2],new AbortController().signal)).toBeNull();
  await expect(fetchLyricsRecord(tracks[2],new AbortController().signal)).rejects.toThrow('unexpected response');
  await expect(fetchLyricsRecord(tracks[2],new AbortController().signal)).rejects.toThrow();
});
it('honors Retry-After and cancels a new lookup before it can bypass the cooldown',async()=>{
  const request=vi.fn().mockResolvedValueOnce(new Response('busy',{status:429,headers:{'Retry-After':'120'}}));vi.stubGlobal('fetch',request);
  await expect(fetchLyricsRecord(tracks[3],new AbortController().signal)).rejects.toThrow('busy');
  await expect(fetchLyricsRecord(tracks[3],AbortSignal.abort(new Error('Track changed')))).rejects.toThrow('Track changed');expect(request).toHaveBeenCalledOnce();
});
