import {fireEvent,render,screen,waitFor} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
vi.mock('../lib/playlist-files',()=>({readCapsuleFile:vi.fn(),saveCapsuleFile:vi.fn(),fingerprintTracks:vi.fn()}));
import {readCapsuleFile,fingerprintTracks,saveCapsuleFile} from '../lib/playlist-files';
import {Workspace} from '../lib/workspace.svelte';
import {demoTracks} from '../lib/demo';
import {capsuleForPlaylist,serializeCapsule} from '../lib/capsule';
import PlaylistTransfer from './PlaylistTransfer.svelte';
const tracks=demoTracks(),track=tracks[2];
function workspace(){const w=new Workspace();w.tracks=tracks;w.ready=true;w.queue=[track.id];w.current=0;w.position=42000;return w;}
function source(){const w=workspace();return capsuleForPlaylist({id:'source',name:'Night',ids:[track.id]},tracks,w.snapshot(),new Map());}

it('reviews and creates a playlist without changing playback and retains unmatched references',async()=>{
  const w=workspace(),capsule=source();capsule.entries.push({...capsule.entries[0],title:'Missing recording',libraryId:'missing'});
  render(PlaylistTransfer,{w});
  await fireEvent.click(screen.getByRole('button',{name:'Paste capsule'}));
  await fireEvent.input(screen.getByRole('textbox',{name:'Playlist capsule JSON'}),{target:{value:serializeCapsule(capsule)}});
  await fireEvent.click(screen.getByRole('button',{name:'Review references'}));
  expect(screen.getByText('1 matched · 1 unresolved · No playback changes')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button',{name:'Create playlist'}));
  await waitFor(()=>expect(w.session.playlists).toHaveLength(1));
  expect(w.queue).toEqual([track.id]);expect(w.position).toBe(42000);
  const list=w.session.playlists[0];expect(list.ids[0]).toBe(track.id);expect(list.ids[1]).toMatch(/^capsule:/);expect(JSON.parse(list.capsule!).entries).toHaveLength(2);
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('does not auto-accept a metadata-only suggestion',async()=>{
  const w=workspace(),capsule=source();capsule.entries[0].libraryId='foreign-library';
  render(PlaylistTransfer,{w});await fireEvent.click(screen.getByRole('button',{name:'Paste capsule'}));
  await fireEvent.input(screen.getByRole('textbox',{name:'Playlist capsule JSON'}),{target:{value:serializeCapsule(capsule)}});
  await fireEvent.click(screen.getByRole('button',{name:'Review references'}));
  expect(screen.getByText('0 matched · 1 unresolved · No playback changes')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button',{name:'Choose track'}));
  await fireEvent.click(screen.getByRole('button',{name:track.title+' · '+track.artist+' · '+track.album}));
  expect(screen.getByText('1 matched · 0 unresolved · No playback changes')).toBeTruthy();
});

it('keeps an unsaved import and retries persistence without creating a second playlist',async()=>{
  const w=workspace(),flush=vi.spyOn(w,'flush').mockResolvedValueOnce(false).mockResolvedValueOnce(true);
  render(PlaylistTransfer,{w});await fireEvent.click(screen.getByRole('button',{name:'Paste capsule'}));
  await fireEvent.input(screen.getByRole('textbox',{name:'Playlist capsule JSON'}),{target:{value:serializeCapsule(source())}});
  await fireEvent.click(screen.getByRole('button',{name:'Review references'}));await fireEvent.click(screen.getByRole('button',{name:'Create playlist'}));
  expect((await screen.findByRole('alert')).textContent).toContain('could not be saved');
  expect(w.session.playlists).toHaveLength(1);
  await fireEvent.click(screen.getByRole('button',{name:'Retry save'}));await waitFor(()=>expect(flush).toHaveBeenCalledTimes(2));expect(w.session.playlists).toHaveLength(1);
});

it('rebuilds a saved review from the current playlist so resolved choices and later additions survive',async()=>{
  const w=workspace(),capsule=source();capsule.entries[0].libraryId='foreign';
  const list={id:'imported',name:'Edited name',ids:[track.id,tracks[0].id],capsule:serializeCapsule(capsule)};w.session.playlists=[list];
  render(PlaylistTransfer,{w,list});await fireEvent.click(screen.getByRole('button',{name:'Resolve saved references'}));
  expect(screen.getByText('2 matched · 0 unresolved · No playback changes')).toBeTruthy();
  await fireEvent.click(screen.getByRole('button',{name:'Update playlist'}));await waitFor(()=>expect(w.session.playlists[0].ids).toEqual([track.id,tracks[0].id]));
  expect(w.session.playlists).toHaveLength(1);expect(w.session.playlists[0].name).toBe('Edited name');
});
