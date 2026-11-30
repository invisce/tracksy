import {expect,it,vi} from 'vitest';
vi.mock('@tauri-apps/api/core',()=>({invoke:vi.fn(),isTauri:()=>true,convertFileSrc:(s:string)=>s}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:vi.fn()}));
import {invoke} from '@tauri-apps/api/core';
import {command,setQueue,processing,artistHistory,importFiles,fullscreenWindow,saveSession} from './client';
import {open} from '@tauri-apps/plugin-dialog';
import {processingDefaults,defaults} from './model';
it('keeps queue changes and transport controls ordered across slow and rejected native work',async()=>{
  let release:()=>void=()=>{};
  vi.mocked(invoke).mockImplementationOnce(()=>new Promise(resolve=>release=()=>resolve(undefined))).mockRejectedValueOnce(new Error('Queue unavailable')).mockResolvedValue(undefined);
  const first=command('pause'),second=setQueue(['a'],0,0,true),third=command('seek',4000);
  const caught=second.catch(e=>e.message);
  await vi.waitFor(()=>expect(invoke).toHaveBeenCalledTimes(1));release();await first;
  expect(await caught).toBe('Queue unavailable');await third;
  expect(vi.mocked(invoke).mock.calls.map(([name])=>name)).toEqual(['desktop_control','desktop_queue','desktop_control']);
  expect(vi.mocked(invoke).mock.calls[2][1]).toEqual({action:'seek',value:4000});
});
it('serializes rapid stereo changes so old native work cannot overwrite the final setting',async()=>{
  vi.mocked(invoke).mockClear();
  let release:()=>void=()=>{};
  vi.mocked(invoke).mockImplementationOnce(()=>new Promise(resolve=>release=()=>resolve(undefined))).mockResolvedValue(undefined);
  const a=processing({...processingDefaults,crossfeed_enabled:true,crossfeed:.4});
  const b=processing({...processingDefaults,crossfeed_enabled:true,crossfeed:.7});
  await vi.waitFor(()=>expect(invoke).toHaveBeenCalledTimes(1));release();await a;await b;
  expect(vi.mocked(invoke).mock.calls[1][1]).toMatchObject({settings:{crossfeed:.7}});
});
it('passes the exact artist identity and pagination cursor to the ledger',async()=>{
  const after={first_at:1000,id:'local-1'};
  await artistHistory("O'Brien & 東京",after);
  expect(invoke).toHaveBeenLastCalledWith('desktop_history_artist',{artist:"O'Brien & 東京",after});
});
it('selects folders separately and routes them through the shared native importer',async()=>{
  vi.mocked(open).mockResolvedValueOnce(['D:/Music','D:/Other']);
  await importFiles(true);
  expect(open).toHaveBeenLastCalledWith({multiple:true,directory:true});
  expect(invoke).toHaveBeenLastCalledWith('desktop_import',{paths:['D:/Music','D:/Other']});
  const calls=vi.mocked(invoke).mock.calls.length;
  vi.mocked(open).mockResolvedValueOnce(null);await importFiles(true);expect(invoke).toHaveBeenCalledTimes(calls);
});
it('sets native fullscreen rather than maximizing the window',async()=>{
  await fullscreenWindow(true);expect(invoke).toHaveBeenLastCalledWith('desktop_fullscreen',{enabled:true});
  await fullscreenWindow();expect(invoke).toHaveBeenLastCalledWith('desktop_fullscreen',{enabled:null});
});
it('orders workspace writes and recovers after a failed save',async()=>{
  vi.mocked(invoke).mockClear();let release:()=>void=()=>{};
  vi.mocked(invoke).mockImplementationOnce(()=>new Promise(resolve=>release=()=>resolve(undefined))).mockRejectedValueOnce(new Error('Disk unavailable')).mockResolvedValue(undefined);
  const first=saveSession({...defaults,position:1});
  const second=saveSession({...defaults,position:2}).catch(e=>e.message);
  const third=saveSession({...defaults,position:3});
  await vi.waitFor(()=>expect(invoke).toHaveBeenCalledTimes(1));release();await first;
  expect(await second).toBe('Disk unavailable');await third;
  expect(vi.mocked(invoke).mock.calls.map(([,args])=>args)).toEqual([1,2,3].map(position=>({session:{...defaults,position}})));
});
