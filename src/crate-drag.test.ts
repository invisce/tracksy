import {fireEvent,render,screen,waitFor} from '@testing-library/svelte';
import {expect,it} from 'vitest';
import App from './App.svelte';
import {previewStorageKey} from './lib/client';

it('saves a selected batch once without changing playback, and cancels on Escape and blur',async()=>{
  render(App);await screen.findByRole('heading',{name:'A Place Between'});
  await fireEvent.click(screen.getByRole('button',{name:'Select Notes from the Blue Hour'}));
  await fireEvent.click(screen.getByRole('button',{name:'Select Slow Architecture'}));
  const row=screen.getByRole('button',{name:'Play Notes from the Blue Hour by Vesper'}).closest('[role=row]')!;
  const payload=new Map<string,string>();const dataTransfer={types:['tracksy/track'],setData:(key:string,value:string)=>payload.set(key,value),getData:(key:string)=>payload.get(key)||'',effectAllowed:'',dropEffect:''};
  await fireEvent.dragStart(row,{dataTransfer});
  await fireEvent.drop(await screen.findByRole('button',{name:'Save dragged tracks to Saved tracks'}),{dataTransfer});
  await fireEvent(window,new Event('beforeunload'));
  await waitFor(()=>expect(JSON.parse(localStorage.getItem(previewStorageKey)!).crate).toEqual(['preview-0','preview-1']));
  expect(screen.getByRole('heading',{name:'A Place Between'})).toBeTruthy();
  await fireEvent.dragEnd(window);
  await waitFor(()=>expect(screen.queryByRole('region',{name:'Playlist drop targets'})).toBeNull());
  await fireEvent.dragStart(row,{dataTransfer});await screen.findByRole('region',{name:'Playlist drop targets'});
  await fireEvent.keyDown(window,{key:'Escape'});
  await waitFor(()=>expect(screen.queryByRole('region',{name:'Playlist drop targets'})).toBeNull());
  await fireEvent.dragStart(row,{dataTransfer});await screen.findByRole('region',{name:'Playlist drop targets'});
  await fireEvent.blur(window);await waitFor(()=>expect(screen.queryByRole('region',{name:'Playlist drop targets'})).toBeNull());
});
