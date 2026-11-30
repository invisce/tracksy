import {expect,it,vi} from 'vitest';
vi.mock('@tauri-apps/api/core',()=>({invoke:vi.fn(),Channel:class{onmessage:unknown=()=>{};}}));
import {invoke} from '@tauri-apps/api/core';
import {capsuleFilename,readCapsuleFile,saveCapsuleFile,fingerprintTracks} from './playlist-files';
const json=JSON.stringify({format:'tracksy-playlist',version:1,name:'Night',entries:[]});
it('uses safe export names and does not write when the save picker is cancelled',async()=>{
  expect(capsuleFilename('../CON')).not.toContain('/');expect(capsuleFilename('CON')).toBe('Playlist CON.tracksy.json');
  vi.mocked(invoke).mockClear().mockResolvedValueOnce(false);
  expect(await saveCapsuleFile('Night',json)).toBe(false);
  vi.mocked(invoke).mockResolvedValueOnce(true);
  expect(await saveCapsuleFile('Night',json)).toBe(true);expect(invoke).toHaveBeenLastCalledWith('desktop_capsule_write',{name:'Night.tracksy.json',value:json});
});
it('validates imported JSON before returning it to the workspace',async()=>{
  vi.mocked(invoke).mockResolvedValueOnce('invalid');
  await expect(readCapsuleFile()).rejects.toThrow('valid JSON');
  vi.mocked(invoke).mockResolvedValueOnce(null);expect(await readCapsuleFile()).toBeNull();
});
it('cancels only its own native hash job and discards a late reply',async()=>{
  vi.mocked(invoke).mockClear();let release:(value:unknown)=>void=()=>{};
  vi.mocked(invoke).mockImplementationOnce(()=>new Promise(resolve=>release=resolve)).mockResolvedValue(undefined);
  const stop=new AbortController(),result=fingerprintTracks(['a','a'],stop.signal,vi.fn()).catch(e=>e.name);
  const args=vi.mocked(invoke).mock.calls[0][1] as {ids:string[];token:string};expect(args.ids).toEqual(['a']);
  stop.abort();expect(invoke).toHaveBeenLastCalledWith('desktop_capsule_cancel',{token:args.token});
  release({hashes:{a:'ab'.repeat(32)},errors:[],failed:0});expect(await result).toBe('AbortError');
});
