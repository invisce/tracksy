import {fireEvent,render,screen,waitFor} from '@testing-library/svelte';
import {expect,it,vi} from 'vitest';
vi.mock('../lib/client',()=>({native:true,processing:vi.fn(),soundProfiles:vi.fn().mockResolvedValue({profiles:[],bindings:[],device:'Headphones'}),saveSoundProfile:vi.fn(),bindSoundProfile:vi.fn(),deleteSoundProfile:vi.fn()}));
import {processing,saveSoundProfile} from '../lib/client';
import {processingDefaults} from '../lib/model';
import {Workspace} from '../lib/workspace.svelte';
import SoundProfiles from './SoundProfiles.svelte';

it('waits for native acceptance before saving a profile of the new sound',async()=>{
  const w=new Workspace();let accept:()=>void=()=>{};
  vi.mocked(processing).mockImplementationOnce(()=>new Promise<void>(r=>accept=r));
  vi.mocked(saveSoundProfile).mockImplementation(async p=>({...p,id:'saved'}));
  render(SoundProfiles,{w});
  await fireEvent.input(screen.getByRole('textbox',{name:'Sound profile name'}),{target:{value:'Headphone room'}});
  const pending=w.setProcessing({...structuredClone(processingDefaults),crossfeed_enabled:true,crossfeed:.7});
  const button=await screen.findByRole('button',{name:'Applying sound…'});
  expect((button as HTMLButtonElement).disabled).toBe(true);
  await fireEvent.submit(button.closest('form')!);
  expect(saveSoundProfile).not.toHaveBeenCalled();
  accept();await pending;
  await waitFor(()=>expect((screen.getByRole('button',{name:'Save sound'}) as HTMLButtonElement).disabled).toBe(false));
  await fireEvent.submit(screen.getByRole('button',{name:'Save sound'}).closest('form')!);
  await waitFor(()=>expect(saveSoundProfile).toHaveBeenCalledWith(expect.objectContaining({processing:expect.objectContaining({crossfeed_enabled:true,crossfeed:.7})})));
  clearTimeout(w.messageTimer);
});
