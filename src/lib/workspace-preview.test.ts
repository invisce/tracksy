import {expect,it,vi} from 'vitest';
vi.mock('./client',()=>({native:false,previewStorageKey:'tracksy-loop-test'}));
import {Workspace} from './workspace.svelte';
import {demoTracks} from './demo';

it('releases a preview loop at the audible position after multiple wraps',async()=>{
  vi.useFakeTimers();
  const now=vi.spyOn(performance,'now').mockReturnValue(1000);
  try {
    const w=new Workspace();w.tracks=demoTracks();w.queue=[w.tracks[0].id];
    w.clock({status:'Playing',position_ms:1000,duration_ms:20000,volume:1});
    await w.control('loop',{trackId:w.tracks[0].id,startMs:1000,endMs:2000});
    w.tick(3500);expect(w.position).toBe(1500);
    now.mockReturnValue(3500);await w.control('loop',null);
    w.tick(3600);expect(w.position).toBe(1600);
    expect(w.phraseLoop).toBeNull();
    vi.clearAllTimers();
  } finally { now.mockRestore();vi.useRealTimers(); }
});
