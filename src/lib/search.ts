import type { Track } from './model';

export interface SearchEntry { id: string; title: string; detail: string; key: string; track?: Track }
const actions: SearchEntry[] = [
  {id:'tools-studio',title:'Audio studio',detail:'Equalizer, balance, and ReplayGain',key:''},
  {id:'tools-bookmarks',title:'Open bookmarks',detail:'Saved playback positions and notes',key:''},
  {id:'tools-metadata',title:'Edit current track details',detail:'Library metadata and ratings',key:''},
  { id: 'studio', title: 'Studio workspace', detail: 'Library + now playing', key: 'F2' },
  { id: 'crate', title: 'Collection workspace', detail: 'Expanded collection', key: 'F1' },
  { id: 'theater', title: 'Theater workspace', detail: 'Fullscreen now playing', key: 'F3' },
  { id: 'lyrics', title: 'Fullscreen lyrics', detail: 'Fullscreen lyric view', key: '' },
  { id: 'import', title: 'Import local audio', detail: 'FLAC, MP3, WAV', key: '' },
  { id: 'filter', title: 'Show local FLACs', detail: 'Offline library filter', key: '' },
  { id: 'favorites', title: 'Open favorites', detail: 'Your saved tracks', key: '' },
  { id: 'queue', title: 'Open queue', detail: 'Upcoming tracks', key: '' },
  { id: 'stats', title: 'Open statistics', detail: 'Listening history', key: '' },
  { id:'shortcuts',title:'Keyboard shortcuts',detail:'Playback and navigation keys',key:'?' },
  { id:'import-folder',title:'Import folder',detail:'Include audio from subfolders',key:'' },
];

const fold = (text: string) => text.normalize('NFKD').replace(/\p{M}/gu,'').toLowerCase();
type Indexed = { entry: SearchEntry; title: string; detail: string };
const indexActions: Indexed[] = actions.map(entry => ({entry,title:fold(entry.title),detail:fold(entry.detail)}));
// Imports and metadata edits replace the track array, so the old index can be collected.
const indexes = new WeakMap<Track[],Indexed[]>();
function rank(text: string, query: string) {
  const at = text.indexOf(query);
  if (at >= 0) return at === 0 ? 200 : 150-Math.min(50,at);
  let cursor = 0, gaps = 0;
  for (const char of query) {
    const found = text.indexOf(char,cursor); if (found < 0) return 0;
    gaps += found-cursor; cursor = found+char.length;
  }
  return Math.max(1,80-gaps);
}
export function searchEntries(tracks: Track[], query: string): SearchEntry[] {
  const tokens = fold(query).trim().split(/\s+/).filter(Boolean);
  if (!tokens.length) return actions.slice(0,10);
  let index = indexes.get(tracks);
  if (!index) {
    index = [...indexActions,...tracks.map(track => ({entry:{id:track.id,title:track.title,detail:`${track.artist} · ${track.album}`,key:'Play',track},title:fold(track.title),detail:fold(`${track.artist} ${track.album} ${track.codec}`)}))];
    indexes.set(tracks,index);
  }
  const best: {entry:SearchEntry;score:number}[] = [];
  for (const item of index) {
    let score = 0;
    for (const token of tokens) {
      const title = rank(item.title,token), detail = rank(item.detail,token);
      const match = Math.max(title ? title+20 : 0,detail);
      if (!match) { score = 0; break; } score += match;
    }
    if (!score) continue;
    let at = best.findIndex(hit => score > hit.score); if (at < 0) at = best.length;
    if (at < 10) { best.splice(at,0,{entry:item.entry,score}); if (best.length > 10) best.pop(); }
  }
  return best.map(hit => hit.entry);
}
