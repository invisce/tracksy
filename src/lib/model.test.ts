import { describe, expect, it } from 'vitest';
import { restoreSession, windowRange, filterTracks, moveQueue, availableQueue, queueKeys } from './model';
import { demoTracks } from './demo';
describe('workspace contracts', () => {
  it('recovers from corrupt state and clamps imported values', () => {
    expect(restoreSession(null).layout).toBe('studio');
    expect(restoreSession({ version: 1, layout: 'lyrics' }).layout).toBe('lyrics');
    const s = restoreSession({ version: 1, layout: 'bad', volume: 999, paneWidth: -5, queue: ['a', null, 2], bookmarks: { a: [12, -1, 'bad'] } });
    expect(s.volume).toBe(1); expect(s.paneWidth).toBe(280); expect(s.queue).toEqual(['a']); expect(s.bookmarks.a).toEqual([12]);
  });
  it('bounds the DOM for a large library, including empty and last windows', () => {
    expect(windowRange(0, 600, 0)).toEqual({ start: 0, end: 0 });
    const r = windowRange(240000, 600, 10000);
    expect(r.end - r.start).toBeLessThan(30);
    expect(windowRange(479900, 600, 10000).end).toBe(10000);
  });
  it('combines source, metadata, and collection filters', () => {
    const tracks = demoTracks();
    expect(filterTracks(tracks, 'local', 'vesper flac', [], [])).toHaveLength(3);
    expect(filterTracks(tracks, 'favorites', '', ['preview-2'], [])).toEqual([tracks[2]]);
    expect(filterTracks(tracks, 'all', 'missing', [], [])).toHaveLength(0);
  });
  it('moves a queue item without losing or duplicating entries', () => {
    expect(moveQueue(['a', 'b', 'c'], 2, 0)).toEqual(['c', 'a', 'b']);
    expect(moveQueue(['a'], -1, 0)).toEqual(['a']);
  });
  it('keeps the selected occurrence of repeated tracks while filtering unavailable files',()=>{
    expect(availableQueue(['gone','a','b','a'],3,new Set(['a','b']))).toEqual({ids:['a','b','a'],current:2,keptCurrent:true});
    expect(availableQueue(['a','gone','b'],1,new Set(['a','b']))).toEqual({ids:['a','b'],current:1,keptCurrent:false});
    const tracks=demoTracks();expect(new Set(queueKeys([tracks[0],tracks[1],tracks[0]])).size).toBe(3);
  });
});


it('migrates saved crate tracks to a real playlist without duplicating or losing saved lists',()=>{
const session=restoreSession({version:1,source:'crate',crate:['a','a','missing'],playlists:[{id:'night',name:'Night',ids:['b']}]});
expect(session.source).toBe('all');expect(session.activeCrate).toBe('saved-tracks');
expect(session.playlists.map(p=>p.id)).toEqual(['saved-tracks','night']);
expect(session.playlists[0].ids).toEqual(['a','missing']);
expect(restoreSession(session).playlists).toEqual(session.playlists);
});
