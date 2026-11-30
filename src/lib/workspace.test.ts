import { expect, it, vi } from 'vitest';
import { processingDefaults } from './model';
import { demoTracks } from './demo';

vi.mock('./client', () => ({ native: true, boot:vi.fn(), command:vi.fn(), setQueue: vi.fn(), saveSession: vi.fn(), processing: vi.fn(), mixing:vi.fn(),importFiles:vi.fn() }));
import { setQueue, processing, boot, command, saveSession,importFiles } from './client';
import { Workspace } from './workspace.svelte';
it('imports folders through the shared library merge and prevents overlapping dialogs',async()=>{
  const w=new Workspace();let finish:(value:{tracks:ReturnType<typeof demoTracks>;errors:string[]}|null)=>void=()=>{};
  vi.mocked(importFiles).mockImplementationOnce(()=>new Promise(resolve=>finish=resolve));
  const pending=w.import(true);await w.import(false);expect(importFiles).toHaveBeenCalledTimes(1);expect(importFiles).toHaveBeenCalledWith(true);
  finish({tracks:demoTracks(),errors:[]});await pending;expect(w.tracks).toHaveLength(12);expect(w.importing).toBe(false);clearTimeout(w.messageTimer);
});

it('copies valid tracks to playlists once, preserving missing existing entries and playback',()=>{
  const w=new Workspace();w.tracks=demoTracks();w.queue=['preview-2'];w.current=0;
  w.session.crate=['offline'];w.session.playlists=[{id:'manual',name:'Night',ids:['offline']},{id:'smart',name:'Automatic',ids:[],rule:{source:'all',codec:'all',minRating:0,favorites:false}}];
  const ids=['preview-0','missing','preview-0','preview-1'];w.crate(ids);w.crate(ids);w.saveToCrate('manual',ids);
  expect(w.session.crate).toEqual(['offline','preview-0','preview-1']);
  expect(w.session.playlists[0].ids).toEqual(['offline','preview-0','preview-1']);
  expect(w.session.playlists[1].ids).toEqual([]);expect(w.queue).toEqual(['preview-2']);
  clearTimeout(w.messageTimer);
});

it('wraps the playhead at loop end while paused frames stay fixed',()=>{
  const now=vi.spyOn(performance,'now').mockReturnValue(1000);
  const w=new Workspace();w.phraseLoop={trackId:'song',startMs:1000,endMs:2000};
  w.clock({status:'Playing',position_ms:1950,duration_ms:20000,volume:1});
  w.tick(1100);expect(w.position).toBe(1050);
  w.clock({status:'Paused',position_ms:1600,duration_ms:20000,volume:1});
  w.tick(8000);expect(w.position).toBe(1600);
  now.mockRestore();
});

it('freezes paused lyrics, slews small heartbeat drift, and snaps transport seeks',()=>{
  const now=vi.spyOn(performance,'now').mockReturnValue(1000);
  const w=new Workspace();w.clock({status:'Playing',position_ms:1000,duration_ms:20000,volume:1});
  now.mockReturnValue(1100);w.clock({status:'Playing',position_ms:1150,duration_ms:20000,volume:1},true);expect(w.position).toBe(1110);
  w.clock({status:'Paused',position_ms:6000,duration_ms:20000,volume:1});w.tick(9000);expect(w.position).toBe(6000);
  w.clock({status:'Playing',position_ms:12000,duration_ms:20000,volume:1});expect(w.position).toBe(12000);now.mockRestore();
});
it('holds a new song at zero until audio advances and bounds extrapolation during a stall',()=>{
  const now=vi.spyOn(performance,'now').mockReturnValue(1000);
  const w=new Workspace();w.clock({status:'Playing',position_ms:0,duration_ms:20000,volume:1},false,false);
  w.tick(5000);expect(w.position).toBe(0);
  now.mockReturnValue(5000);w.clock({status:'Playing',position_ms:40,duration_ms:20000,volume:1},true,true);
  w.tick(5050);expect(w.position).toBe(90);
  w.tick(9000);expect(w.position).toBe(160);
  now.mockReturnValue(9000);w.clock({status:'Playing',position_ms:40,duration_ms:20000,volume:1},true,false);
  w.tick(10000);expect(w.position).toBe(40);
  now.mockRestore();
});

it('keeps the queue intact and reports a failed native update', async () => {
  vi.useFakeTimers();
  try {
    const w = new Workspace();
    w.tracks = demoTracks(); w.queue = ['preview-0']; w.ready = true;
    vi.mocked(setQueue).mockRejectedValueOnce(new Error('Device unavailable'));
    await w.enqueue(w.tracks[1]);
    expect(w.queue).toEqual(['preview-0']);
    expect(w.message).toContain('Device unavailable');
    expect(w.message).not.toContain('added to queue');
    vi.clearAllTimers();
  } finally { vi.useRealTimers(); }
});
it('restores a native workspace, filters missing tracks, and flushes the actual queue position', async () => {
  vi.useFakeTimers();
  try {
    vi.mocked(boot).mockResolvedValueOnce({tracks:demoTracks(),session:{version:1,queue:['missing','preview-0','preview-0','preview-2'],current:1,position:12345,scroll:560,lens:'spines',layout:'crate',volume:.4,processing:{enabled:true,gains:Array(10).fill(1)}}});
    const w=new Workspace();await w.init();
    expect(w.ready).toBe(true);expect(w.resumed).toBe(true);expect(w.queue).toEqual(['preview-0','preview-0','preview-2']);
    expect(w.selected?.id).toBe('preview-0');expect(w.position).toBe(12345);expect(w.session.scroll).toBe(560);expect(w.session.lens).toBe('spines');
    expect(setQueue).toHaveBeenLastCalledWith(['preview-0','preview-0','preview-2'],0,12345,false,'',true,{shuffle:false,repeat:'Off'});
    expect(command).toHaveBeenCalledWith('volume',.4);
    await w.flush();expect(saveSession).toHaveBeenLastCalledWith(expect.objectContaining({queue:['preview-0','preview-0','preview-2'],position:12345,scroll:560}));
    vi.clearAllTimers();
  } finally {vi.useRealTimers();}
});

it('keeps saved audio settings unchanged when the native engine rejects them', async () => {
  vi.useFakeTimers();
  try {
    const w = new Workspace(); w.ready = true;
    vi.mocked(processing).mockRejectedValueOnce(new Error('Audio engine unavailable'));
    expect(await w.setProcessing({...structuredClone(processingDefaults),enabled:true})).toBe(false);
    expect(w.session.processing.enabled).toBe(false); expect(w.message).toContain('Audio engine unavailable');
    vi.clearAllTimers();
  } finally {vi.useRealTimers();}
});

it('keeps an older reply from replacing a pending edit and restores the last accepted sound on failure',async()=>{
  vi.useFakeTimers();
  try {
    let accept:()=>void=()=>{}, reject:(e:Error)=>void=()=>{};
    vi.mocked(processing).mockImplementationOnce(()=>new Promise<void>(r=>accept=r)).mockImplementationOnce(()=>new Promise<void>((_,r)=>reject=r));
    const w=new Workspace();
    const a={...structuredClone(processingDefaults),crossfeed_enabled:true,crossfeed:.4};
    const b={...a,focus_enabled:true,focus:.6};
    const first=w.setProcessing(a),second=w.setProcessing(b);
    expect(w.soundPending).toBe(true);
    accept();await first;
    expect(w.session.processing.crossfeed_enabled).toBe(false);
    reject(new Error('Unavailable'));expect(await second).toBe(false);
    expect(w.soundPending).toBe(false);
    expect(w.session.processing).toEqual(a);
    expect(w.message).toContain('Unavailable');
    vi.clearAllTimers();
  } finally {vi.useRealTimers();}
});


it('moves an existing upcoming occurrence to next without resetting playback or loops',async()=>{
  const w=new Workspace();w.tracks=demoTracks();w.queue=['preview-0','preview-1','preview-2','preview-1'];w.current=0;
  w.clock({status:'Playing',position_ms:12345,duration_ms:200000,volume:1});
  w.phraseLoop={trackId:'preview-0',startMs:10000,endMs:15000};
  await w.enqueue(w.tracks[2],true);
  expect(w.queue).toEqual(['preview-0','preview-2','preview-1','preview-1']);
  expect(w.position).toBe(12345);expect(w.flowing).toBe(true);expect(w.phraseLoop).not.toBeNull();
  expect(setQueue).toHaveBeenLastCalledWith(w.queue,0,0,false,'',false,undefined,true);
  await w.enqueue(w.tracks[0],true);
  expect(w.queue).toEqual(['preview-0','preview-0','preview-2','preview-1','preview-1']);
  expect(w.current).toBe(0);clearTimeout(w.messageTimer);
});
it('materializes legacy smart lists once, preserving IDs and offline entries',async()=>{
  vi.mocked(boot).mockResolvedValueOnce({tracks:demoTracks(),session:{version:1,playlists:[{id:'legacy',name:'Smart Crate',ids:['offline'],rule:{source:'local',codec:'lossless',minRating:5,favorites:true}}],ratings:{'preview-0':5},favorites:['preview-0']}});
  const w=new Workspace();await w.init();
  expect(w.session.playlists.find(p=>p.id==='legacy')).toEqual({id:'legacy',name:'Playlist',ids:['offline','preview-0']});
  w.rate(['preview-0'],0);expect(w.session.playlists.find(p=>p.id==='legacy')?.ids).toEqual(['offline','preview-0']);
  clearTimeout(w.timer);clearTimeout(w.messageTimer);
});
