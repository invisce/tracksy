import {Channel,invoke} from '@tauri-apps/api/core';
import {parseCapsule} from './capsule';

export interface FingerprintProgress {done:number;total:number}
export interface FingerprintResult {hashes:Record<string,string>;errors:{id:string;message:string}[];failed:number}
export function capsuleFilename(name:string){
  let clean=name.replace(/[<>:"/\\|?*\u0000-\u001f]/g,' ').trim().replace(/[. ]+$/g,'').slice(0,80)||'Playlist';
  if(/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(clean))clean='Playlist '+clean;
  return clean+'.tracksy.json';
}
export async function readCapsuleFile(){
  const value=await invoke<string|null>('desktop_capsule_read');
  if(value===null)return null;
  parseCapsule(value);return value;
}
export async function saveCapsuleFile(name:string,value:string){
  parseCapsule(value);
  return invoke<boolean>('desktop_capsule_write',{name:capsuleFilename(name),value});
}
export async function fingerprintTracks(ids:string[],signal:AbortSignal,onprogress:(progress:FingerprintProgress)=>void):Promise<FingerprintResult>{
  if(signal.aborted)throw new DOMException('Cancelled','AbortError');
  const token=crypto.randomUUID(),progress=new Channel<FingerprintProgress>();
  progress.onmessage=value=>{if(!signal.aborted&&Number.isInteger(value.done)&&Number.isInteger(value.total)&&value.done>=0&&value.total>=value.done&&value.total<=10000)onprogress(value);};
  const cancel=()=>{void invoke('desktop_capsule_cancel',{token}).catch(()=>{});};
  signal.addEventListener('abort',cancel,{once:true});
  try{
    const result=await invoke<FingerprintResult>('desktop_capsule_hash',{ids:[...new Set(ids)],token,progress});
    if(signal.aborted)throw new DOMException('Cancelled','AbortError');
    return result;
  }catch(error){if(signal.aborted)throw new DOMException('Cancelled','AbortError');throw error;}
  finally{signal.removeEventListener('abort',cancel);progress.onmessage=()=>{};}
}
