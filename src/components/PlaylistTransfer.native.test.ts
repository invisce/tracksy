import {act,fireEvent,render,screen,waitFor} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
vi.mock('../lib/client',async original=>({...await original<typeof import('../lib/client')>(),native:true,saveSession:vi.fn().mockResolvedValue(undefined),saveSoundProfile:vi.fn()}));
vi.mock('../lib/playlist-files',()=>({readCapsuleFile:vi.fn(),saveCapsuleFile:vi.fn(),fingerprintTracks:vi.fn()}));
import {readCapsuleFile,fingerprintTracks,saveCapsuleFile,type FingerprintResult} from '../lib/playlist-files';
import {Workspace} from '../lib/workspace.svelte';
import {demoTracks} from '../lib/demo';
import {capsuleForPlaylist,serializeCapsule} from '../lib/capsule';
import PlaylistTransfer from './PlaylistTransfer.svelte';
const track=demoTracks()[2],hash='ab'.repeat(32);
function setup(){const w=new Workspace();w.tracks=demoTracks();w.ready=true;w.queue=[track.id];w.position=42000;const list={id:'night',name:'Night',ids:[track.id]};w.session.playlists=[list];return {w,list};}
it('prepares a fingerprinted export for review and saves only after the explicit save click',async()=>{
  const {w,list}=setup();vi.mocked(fingerprintTracks).mockResolvedValue({hashes:{[track.id]:hash},errors:[],failed:0});vi.mocked(saveCapsuleFile).mockClear().mockResolvedValue(true);
  render(PlaylistTransfer,{w,list});await fireEvent.click(screen.getByRole('button',{name:'Export playlist'}));await fireEvent.click(screen.getByRole('button',{name:'Prepare export'}));
  const preview=await screen.findByRole('textbox',{name:'Export preview'});
  expect(JSON.parse((preview as HTMLTextAreaElement).value).entries[0].sha256).toBe(hash);expect(saveCapsuleFile).not.toHaveBeenCalled();
  await fireEvent.click(screen.getByRole('button',{name:'Save capsule file'}));
  await waitFor(()=>expect(saveCapsuleFile).toHaveBeenCalledOnce());expect(w.queue).toEqual([track.id]);expect(w.position).toBe(42000);
});
it('discards a cancelled hash result without opening a save flow',async()=>{
  const {w,list}=setup();let release:(value:FingerprintResult)=>void=()=>{};vi.mocked(fingerprintTracks).mockImplementationOnce(()=>new Promise(resolve=>release=resolve));vi.mocked(saveCapsuleFile).mockClear();
  render(PlaylistTransfer,{w,list});await fireEvent.click(screen.getByRole('button',{name:'Export playlist'}));await fireEvent.click(screen.getByRole('button',{name:'Prepare export'}));
  await fireEvent.click(screen.getByRole('button',{name:'Cancel check'}));
  await act(async()=>release({hashes:{[track.id]:hash},errors:[],failed:0}));
  expect(screen.queryByRole('textbox',{name:'Export preview'})).toBeNull();expect(saveCapsuleFile).not.toHaveBeenCalled();expect(w.session.playlists).toHaveLength(1);
});
it('checks the whole local collection only on request and upgrades a matching file reference',async()=>{
  const {w,list}=setup();const capsule=capsuleForPlaylist(list,w.tracks,w.snapshot(),new Map([[track.id,hash]]));capsule.entries[0].libraryId='other-library';
  vi.mocked(readCapsuleFile).mockResolvedValueOnce(serializeCapsule(capsule));vi.mocked(fingerprintTracks).mockClear().mockResolvedValue({hashes:{[track.id]:hash},errors:[],failed:0});
  render(PlaylistTransfer,{w});await fireEvent.click(screen.getByRole('button',{name:'Import file'}));
  await screen.findByText('0 matched · 1 unresolved · No playback changes');expect(fingerprintTracks).not.toHaveBeenCalled();
  await fireEvent.click(screen.getByRole('button',{name:'Search entire collection'}));
  await screen.findByText('1 matched · 0 unresolved · No playback changes');
  expect(vi.mocked(fingerprintTracks).mock.calls[0][0]).toEqual(w.tracks.filter(t=>t.source.type==='Local').map(t=>t.id));expect(w.session.playlists).toHaveLength(1);
});
