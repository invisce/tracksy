import {fireEvent,render,screen,waitFor,within} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
vi.mock('../lib/client',()=>({native:true,artistHistory:vi.fn(),history:vi.fn(),artwork:(value:string)=>value}));
import {artistHistory,history} from '../lib/client';
import {Workspace} from '../lib/workspace.svelte';
import {demoTracks} from '../lib/demo';
import ArtistGateway from './ArtistGateway.svelte';
import Statistics from './Statistics.svelte';
import type {ArtistHistory,HistorySummary} from '../lib/history';

const discovery={id:'preview-2',title:'A Place Between',album:'Open Water',first_at:1790000000000,plays:3,listened_ms:120000};
const page:ArtistHistory={artist:'Mira Sol',track_count:2,plays:4,listened_ms:160000,tracks:[discovery],next:{first_at:discovery.first_at,id:discovery.id}};
it('pages the real lineage, preserves the gateway and disables removed library songs',async()=>{
  vi.mocked(artistHistory).mockResolvedValueOnce(page).mockResolvedValueOnce({...page,tracks:[{...discovery,id:'removed',title:'A lost record',album:'Another album',first_at:discovery.first_at+1,plays:1}],next:null});
  const w=new Workspace();w.tracks=demoTracks();const play=vi.spyOn(w,'play').mockResolvedValue();
  render(ArtistGateway,{artist:'Mira Sol',w,onclose:vi.fn()});
  await screen.findByRole('heading',{name:'A Place Between'});
  await fireEvent.click(screen.getByRole('button',{name:'Load more'}));
  await screen.findByText('A lost record');
  expect(artistHistory).toHaveBeenLastCalledWith('Mira Sol',page.next);
  expect(screen.getByRole('heading',{name:'A Place Between'})).toBeTruthy();
  expect((screen.getByRole('button',{name:'Play A lost record'}) as HTMLButtonElement).disabled).toBe(true);
  await fireEvent.click(screen.getByRole('button',{name:'Play A Place Between'}));
  expect(play).toHaveBeenCalledWith(w.tracks[2],w.tracks.filter(t=>t.artist==='Mira Sol'));
  expect(screen.queryByRole('dialog')).toBeNull();
});
it('retries a failed request',async()=>{
  vi.mocked(artistHistory).mockRejectedValueOnce(new Error('Ledger busy')).mockResolvedValueOnce({...page,next:null});
  const w=new Workspace();render(ArtistGateway,{artist:'Mira Sol',w,onclose:vi.fn()});
  expect(await screen.findByRole('alert')).toHaveProperty('textContent',expect.stringContaining('Ledger busy'));
  await fireEvent.click(screen.getByRole('button',{name:'Try again'}));
  await screen.findByRole('heading',{name:'A Place Between'});
});
it('opens a top artist inside Statistics and restores keyboard focus on return',async()=>{
  vi.mocked(history).mockResolvedValue({play_count:4,listened_ms:160000,top_tracks:[],top_artists:[{artist:'Mira Sol',plays:4,listened_ms:160000}],hours:[],sessions:[],instant_skips:[],obsessions:[],ghost_favorites:[]} as unknown as HistorySummary);
  vi.mocked(artistHistory).mockResolvedValueOnce({...page,next:null});
  const w=new Workspace();render(Statistics,{w,onback:vi.fn()});
  await fireEvent.click(await screen.findByRole('button',{name:'Explore Mira Sol gateway'}));
  const gateway=await screen.findByRole('region',{name:'Artist gateway for Mira Sol'});
  await within(gateway).findByRole('heading',{name:'A Place Between'});
  await fireEvent.click(within(gateway).getByRole('button',{name:'All statistics'}));
  await waitFor(()=>expect(document.activeElement).toBe(screen.getByRole('button',{name:'Explore Mira Sol gateway'})));
});
