import { describe, expect, it } from 'vitest';
import { restoreSession, libraryRows, crateTracks, collectionSummary, mixEnvelope, mixDefaults, mixGains, drawerWindow } from './model';
import { demoTracks } from './demo';

it('migrates old stereo settings safely and preserves the new controls across a session roundtrip',()=>{
  const old=restoreSession({version:1});
  expect(old.processing.crossfeed_enabled).toBe(false);expect(old.processing.crossfeed).toBe(.35);expect(old.processing.focus_enabled).toBe(false);
  const saved={...old,processing:{...old.processing,crossfeed_enabled:true,crossfeed:.6,focus_enabled:true,focus:-.3}};
  expect(restoreSession(JSON.parse(JSON.stringify(saved))).processing).toEqual(saved.processing);
  const bad=restoreSession({version:1,processing:{crossfeed:NaN,focus:99,crossfeed_enabled:'yes'}}).processing;
  expect(bad.crossfeed).toBe(.35);expect(bad.focus).toBe(1);expect(bad.crossfeed_enabled).toBe(false);
});

describe('AIMP-inspired collection contracts', () => {
  it('restores older sessions and validates added preferences', () => {
    const old = restoreSession({version:1,bookmarks:{one:[1200]},layout:'studio'});
    expect(old.bookmarks.one).toEqual([1200]); expect(old.processing.enabled).toBe(false); expect(old.groupBy).toBe('none');
    const s = restoreSession({version:1,ratings:{one:99,two:'bad'},processing:{balance:50,gains:[NaN,100],preamp:-999,replaygain:'bad'},playlists:[{id:'a',name:'Crate',ids:['one','one',null]},{id:'a',name:'duplicate',ids:[]},null]});
    expect(s.ratings).toEqual({one:5,two:0});expect(s.processing.balance).toBe(1);expect(s.processing.gains.slice(0,2)).toEqual([0,12]);expect(s.processing.preamp).toBe(-24);expect(s.processing.replaygain).toBe('off');expect(s.playlists).toHaveLength(1);expect(s.playlists[0].ids).toEqual(['one']);
  });
  it('groups without losing tracks, collapses a group, and includes exact totals', () => {
    const tracks=demoTracks();const rows=libraryRows(tracks,'album',new Set());
    expect(rows.filter(r=>r.kind==='group')).toHaveLength(5);expect(rows.filter(r=>r.kind==='track')).toHaveLength(12);
    const group=rows.find(r=>r.kind==='group')!;const collapsed=libraryRows(tracks,'album',new Set([group.key]));
    expect(collapsed.filter(r=>r.kind==='track')).toHaveLength(9);
    expect(collectionSummary(tracks)).toContain('12 tracks');expect(collectionSummary(tracks)).toContain('MB');
  });
  it('smart crates combine source, format, rating, and favorite rules', () => {
    const tracks=demoTracks(),s=restoreSession({version:1,ratings:{'preview-0':5,'preview-2':4},favorites:['preview-0','preview-2']});
    const crate={id:'smart',name:'Favorite lossless',ids:[],rule:{source:'local',codec:'lossless',minRating:5,favorites:true}};
    expect(crateTracks(tracks,crate,s).map(t=>t.id)).toEqual(['preview-0']);
    s.ratings['preview-2']=5;expect(crateTracks(tracks,crate,s)).toHaveLength(2);
  });
  it('manual crates preserve their order and ignore removed library entries', () => {
    const s=restoreSession({version:1});expect(crateTracks(demoTracks(),{id:'c',name:'Crate',ids:['preview-2','missing','preview-0']},s).map(t=>t.id)).toEqual(['preview-2','preview-0']);
  });
  it('validates mix preferences and keeps equal-power envelopes complementary', () => {
    expect(restoreSession({version:1}).mix.seconds).toBe(12);
    expect(restoreSession({version:1,mix:{seconds:99,curve:'bad',bass:'bad'}}).mix).toEqual(mixDefaults);
    expect(restoreSession({version:1,mix:{enabled:false,outgoingDb:-99,incomingStart:999,bassPoint:0}}).mix).toMatchObject({enabled:false,outgoingDb:-12,incomingStart:30,bassPoint:25});
    expect(mixEnvelope(-1,'linear')).toEqual([1,0]);expect(mixEnvelope(2,'linear')).toEqual([0,1]);
    const gains=mixEnvelope(.5,'equal-power');expect(gains[0]**2+gains[1]**2).toBeCloseTo(1);expect(gains[0]).toBeCloseTo(gains[1]);
    expect(mixGains(.5,{...mixDefaults,enabled:false})).toEqual([1,0]);
    expect(mixGains(0,{...mixDefaults,outgoingDb:-6})[0]).toBeCloseTo(10**(-6/20));
  });
});

it('keeps virtual rows aligned before, inside and after an expanding drawer',()=>{
  expect(drawerWindow(0,400,10000,48,2,120).top).toBe(0);
  const inside=drawerWindow(200,400,10000,48,2,120);
  expect(inside.start).toBe(0);
  const after=drawerWindow(4800+120,400,10000,48,2,120);
  expect(after.start).toBe(95);expect(after.top).toBe(95*48+120);
  const closed=drawerWindow(4800,400,10000,48,2,0);
  expect(closed.start).toBe(95);expect(closed.top).toBe(95*48);
});
