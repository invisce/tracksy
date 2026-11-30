import { invoke, isTauri, convertFileSrc } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Track, Session, Playback, Queue, Processing, MetadataPatch, Mix, PhraseLoop } from './model';
import type { HistorySummary, ArtistHistory, ArtistCursor } from './history';
import type { LyricsRecord } from './lyrics';
export interface Timing extends Playback { event_type:'transport'|'heartbeat';system_time_ms:number;track_id:string|null;advancing:boolean;phrase_loop:PhraseLoop|null }
export interface BassEnergy { energy:number;available:boolean }
export interface WaveReply { id:string;key:string;peaks:number[][]|null }
export interface WaveReady extends WaveReply { error:string|null }
export const native = isTauri();
export const previewStorageKey = 'tracksy-preview-session-v2' + (new URLSearchParams(globalThis.location?.search).has('stress') ? '-stress' : '');
export const artwork = (path: string | null) => path ? native ? convertFileSrc(path) : path : '';
export interface Boot { tracks: Track[]; session: unknown }
export const boot = () => invoke<Boot>('desktop_boot');
let saves=Promise.resolve<unknown>(undefined);
export const saveSession = (session:Session) => {
  if(!native)return Promise.resolve(localStorage.setItem(previewStorageKey,JSON.stringify(session)));
  const next=saves.catch(()=>{}).then(()=>invoke('desktop_save',{session}));saves=next;return next;
};
let transport=Promise.resolve<unknown>(undefined);
// Keep user actions ordered while native library lookups run away from the window thread.
function playback(name:string,args:Record<string,unknown>) {const next=transport.catch(()=>{}).then(()=>invoke(name,args));transport=next;return next;}
export const command = (action: string, value?: unknown) => playback('desktop_control', { action, value: value ?? null });
export const setQueue = (ids: string[], current: number, position: number, playing: boolean, playlist = '', restoreSound = false, flags?:{shuffle:boolean;repeat:Session['repeat']}, edit = false) => playback('desktop_queue', { ids, current, position, playing, playlist, restoreSound, shuffle:flags?.shuffle, repeat:flags?.repeat, edit });
export const getWave = (id: string) => invoke<WaveReply>('desktop_wave', { id });
export async function importFiles(directory=false): Promise<{ tracks: Track[]; errors: string[] } | null> {
  const { open } = await import('@tauri-apps/plugin-dialog');
  const paths = await open({ multiple: true, directory, ...(directory?{}:{filters: [{ name: 'Audio', extensions: ['flac', 'mp3', 'wav'] }]}) });
  if (!paths) return null;
  return invoke('desktop_import', { paths: Array.isArray(paths) ? paths : [paths] });
}
export async function subscribe(onClock: (p: Timing) => void, onQueue: (q: Queue) => void, onError: (error: string) => void, onEnergy?: (energy:BassEnergy)=>void, onWave?: (wave:WaveReady)=>void, onSound?: (sound:{processing:Processing;mix:Mix;name?:string})=>void) {
  const results = await Promise.allSettled([
    listen<Timing>('tracksy://timing-clock', e => onClock(e.payload)),
    listen<Queue>('tracksy://queue-updated', e => onQueue(e.payload)),
    listen<string>('tracksy://error', e => onError(e.payload)),
    ...(onEnergy ? [listen<BassEnergy>('tracksy://fft-energy',e=>onEnergy(e.payload))] : []),
    ...(onWave ? [listen<WaveReady>('tracksy://waveform-ready',e=>onWave(e.payload))] : []),
    ...(onSound ? [listen<{processing:Processing;mix:Mix;name?:string}>('tracksy://sound-changed',e=>onSound(e.payload))] : []),
  ]);
  const stops = results.flatMap(result => result.status === 'fulfilled' ? [result.value] : []);
  const failed = results.find(result => result.status === 'rejected');
  if (failed?.status === 'rejected') { stops.forEach(stop => stop()); throw failed.reason; }
  return () => stops.forEach(stop => stop());
}
export const readLyricsCache=(key:string)=>invoke<LyricsRecord|null>('desktop_lyrics_get',{key});
export const saveLyricsCache=(key:string,record:LyricsRecord)=>invoke('desktop_lyrics_save',{key,record});
export const getTrackContext=(id:string)=>invoke<{lyrics:LyricsRecord|null;palette:unknown}>('desktop_track_context',{id});



export const processing = (settings: Processing) => playback('desktop_processing', { settings });
export const mixing = (settings: Mix) => invoke('desktop_mix', { settings });
export const history = () => invoke<HistorySummary>('desktop_history');
export const historyFlush = () => invoke('desktop_history_flush');
export const artistHistory = (artist:string,after:ArtistCursor|null=null) => invoke<ArtistHistory>('desktop_history_artist',{artist,after});
export interface SoundProfile {id:string;name:string;processing:Processing;mix:Mix}
export interface SoundBinding {kind:'album'|'playlist'|'device';target:string;profile:string}
export const soundProfiles = () => invoke<{profiles:SoundProfile[];bindings:SoundBinding[];device:string}>('desktop_profiles');
export const saveSoundProfile = (profile:SoundProfile) => invoke<SoundProfile>('desktop_profile_save',{profile});
export const bindSoundProfile = (binding:SoundBinding) => invoke('desktop_profile_bind',{binding});
export const deleteSoundProfile = (id:string) => invoke('desktop_profile_delete',{id});
export interface PocketStatus {running:boolean;pairing_url:string|null;qr_svg:string|null;expires_in_seconds:number;clients:number}
export const pocket = (action:'start'|'stop'|'status') => invoke<PocketStatus>('desktop_pocket',{action});
export const pocketLyrics = (id:string,lines:{at_ms:number|null;text:string}[]) => invoke('desktop_pocket_lyrics',{id,lines});
export const compactWindow = (enabled:boolean,expanded=false) => native ? invoke('desktop_compact',{enabled,expanded}) : Promise.resolve();
export async function fullscreenWindow(enabled?:boolean):Promise<boolean>{
  if(native)return invoke('desktop_fullscreen',{enabled:enabled??null});
  if(enabled!==undefined && enabled!==!!document.fullscreenElement){
    if(enabled){if(!document.documentElement.requestFullscreen)throw new Error('Fullscreen is unavailable in this browser');await document.documentElement.requestFullscreen();}
    else await document.exitFullscreen();
  }
  return !!document.fullscreenElement;
}
export const metadata = (ids: string[], patch: MetadataPatch, artworkPath: string | null, writeFiles: boolean) => invoke<{tracks:Track[];errors:string[]}>('desktop_metadata', { ids, patch, artworkPath, writeFiles });
export async function chooseArtwork(): Promise<string | null> {
  const { open } = await import('@tauri-apps/plugin-dialog');
  const path = await open({ multiple: false, filters: [{name:'Cover artwork',extensions:['png','jpg','jpeg','webp']}] });
  return typeof path === 'string' ? path : null;
}
