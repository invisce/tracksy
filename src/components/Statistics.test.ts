import {fireEvent,render,screen,waitFor} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
vi.mock('../lib/client',()=>({native:true,history:vi.fn(),artistHistory:vi.fn(),artwork:(value:string)=>value}));
import {history} from '../lib/client';
import {Workspace} from '../lib/workspace.svelte';
import {demoTracks} from '../lib/demo';
import type {HistorySummary} from '../lib/history';
import Statistics from './Statistics.svelte';

const track=demoTracks()[2];
const report:HistorySummary={listened_ms:420000,play_count:4,early_skips:1,started_at:1790000000000,
  top_tracks:[{id:track.id,title:track.title,artist:track.artist,plays:4,listened_ms:120000,last_played_at:1790000000000}],
  top_artists:[],hours:[{hour:20,listened_ms:420000,plays:4,top_artist:track.artist}],
  learned_preferences:[{id:track.id,title:track.title,artist:track.artist,score:.71,examples:3}],
  instant_skips:[],obsessions:[],ghost_favorites:[],sessions:[]};

it('shows recorded history, accessible hourly bars and playable artwork rankings without sessions',async()=>{
  vi.mocked(history).mockResolvedValue(report);
  const w=new Workspace();w.tracks=demoTracks();const play=vi.spyOn(w,'play').mockResolvedValue();
  render(Statistics,{w,onback:vi.fn()});
  const hour=await screen.findByRole('button',{name:'Listening at 20:00'});
  await fireEvent.click(hour);expect(hour.getAttribute('aria-pressed')).toBe('true');
  expect(screen.getByLabelText('Selected listening hour').textContent).toContain('7 min');
  await fireEvent.click(screen.getByRole('button',{name:'Play '+track.title}));
  expect(play).toHaveBeenCalledWith(w.byId.get(track.id),[w.byId.get(track.id)]);
  expect(screen.getByText('Listening estimates')).toBeTruthy();
  expect(screen.queryByText('Listening sessions')).toBeNull();
  expect(screen.queryByRole('slider')).toBeNull();
});

it('keeps loading and errors distinct from a zero-history result and permits retry',async()=>{
  let reject:(error:Error)=>void=()=>{};
  vi.mocked(history).mockImplementationOnce(()=>new Promise((_resolve,no)=>reject=no)).mockResolvedValueOnce({...report,play_count:0,top_tracks:[],hours:[]});
  render(Statistics,{w:new Workspace(),onback:vi.fn()});
  expect(screen.getByRole('status').textContent).toContain('Loading history');
  expect(screen.queryByText('No qualifying plays yet.')).toBeNull();
  reject(new Error('Ledger busy'));
  expect((await screen.findByRole('alert')).textContent).toContain('Ledger busy');
  await fireEvent.click(screen.getByRole('button',{name:'Try again'}));
  await screen.findByText('No qualifying plays yet.');
  await waitFor(()=>expect(screen.queryByRole('alert')).toBeNull());
});

it('does not overlap slow history refreshes or keep polling after leaving Statistics',async()=>{
  vi.useFakeTimers();
  let resolve:(value:HistorySummary)=>void=()=>{};
  vi.mocked(history).mockClear().mockImplementation(()=>new Promise(yes=>resolve=yes));
  const view=render(Statistics,{w:new Workspace(),onback:vi.fn()});
  try{
    await vi.advanceTimersByTimeAsync(45000);expect(history).toHaveBeenCalledOnce();
    view.unmount();resolve(report);
    await vi.advanceTimersByTimeAsync(45000);expect(history).toHaveBeenCalledOnce();
  }finally{view.unmount();vi.useRealTimers();}
});
