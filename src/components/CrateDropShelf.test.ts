import {fireEvent,render,screen} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
import CrateDropShelf from './CrateDropShelf.svelte';
import Library from './Library.svelte';
import {demoTracks} from '../lib/demo';
const crates=[{id:'smart',name:'Automatic',ids:[],rule:{source:'all' as const,codec:'all' as const,minRating:0,favorites:false}},...['After hours','Slow mornings','Extras'].map((name,i)=>({id:'c'+i,name,ids:[]}))];
function transfer(id='preview-0',internal=true){return {types:internal?['tracksy/track']:['text/plain'],getData:vi.fn().mockReturnValue(id),setData:vi.fn(),effectAllowed:'',dropEffect:''};}
it('shows three manual targets and only accepts the active library drag',async()=>{
  const onsave=vi.fn(),oncancel=vi.fn();render(CrateDropShelf,{ids:['preview-0','preview-1'],crates,onsave,oncancel});
  expect(screen.getAllByRole('button')).toHaveLength(3);
  expect(screen.queryByText('Automatic')).toBeNull();expect(screen.queryByText('Extras')).toBeNull();
  const target=screen.getByRole('button',{name:'Save dragged tracks to After hours'});
  await fireEvent.drop(target,{dataTransfer:transfer('other')});expect(onsave).not.toHaveBeenCalled();
  await fireEvent.drop(target,{dataTransfer:transfer('preview-0',false)});expect(onsave).not.toHaveBeenCalled();
  const dataTransfer=transfer();await fireEvent.dragOver(target,{dataTransfer});expect(dataTransfer.dropEffect).toBe('copy');
  await fireEvent.drop(target,{dataTransfer});expect(onsave).toHaveBeenCalledWith('c0',['preview-0','preview-1']);expect(oncancel).toHaveBeenCalled();
});
it('writes the existing queue drag payload before opening crate targets',async()=>{
  const ontrackdrag=vi.fn(),tracks=demoTracks();
  render(Library,{tracks,favorites:[],lens:'tracks',onplay:vi.fn(),onqueue:vi.fn(),onfavorite:vi.fn(),oncontext:vi.fn(),onimport:vi.fn(),ontrackdrag});
  const row=screen.getByRole('button',{name:'Play Notes from the Blue Hour by Vesper'}).closest('[role=row]')!;
  const dataTransfer=transfer();await fireEvent.dragStart(row,{dataTransfer});
  expect(dataTransfer.setData).toHaveBeenCalledWith('tracksy/track','preview-0');expect(dataTransfer.effectAllowed).toBe('copy');expect(ontrackdrag).toHaveBeenCalledWith(expect.anything(),tracks[0]);
});
