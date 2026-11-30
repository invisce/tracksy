import {appearanceDefaults,restoreAppearance,type Appearance} from './appearance';
export type Layout = 'crate' | 'studio' | 'theater' | 'lyrics';
export type Source = { type: 'Local'; data: { path: string } } | { type: 'Spotify'; data: { uri: string; track_id: string } };
export interface Track {
  id: string; title: string; artist: string; album: string; duration_ms: number;
  artwork_url: string | null; source: Source; codec: string; sample_rate: number;
  bit_depth: number; bitrate: number; sleeve?: number; file_size?: number;
  track_gain?: number | null; album_gain?: number | null; track_peak?: number | null; album_peak?: number | null;
}
export interface Queue { tracks: Track[]; current_index: number; is_shuffled: boolean; repeat_mode: 'Off' | 'All' | 'One' }
export interface Playback { status: 'Playing' | 'Paused' | 'Stopped'; position_ms: number; duration_ms: number; volume: number }
export interface PhraseLoop { trackId: string; startMs: number; endMs: number }
export function loopPosition(position: number, loop: PhraseLoop | null) {
  return loop && position >= loop.endMs ? loop.startMs + (position-loop.startMs) % (loop.endMs-loop.startMs) : position;
}
export interface Bookmark { position: number; name: string; note: string }
export interface Crate {
  id: string;
  name: string;
  description?: string;
  color?: string;
  sortBy?: 'custom' | 'title' | 'artist' | 'album' | 'duration';
  ids: string[];
  capsule?: string;
  rule?: { source: string; codec: string; minRating: number; favorites: boolean };
}
export interface Processing { enabled: boolean; gains: number[]; preamp: number; balance: number; replaygain: 'off' | 'track' | 'album'; crossfeed_enabled: boolean; crossfeed: number; focus_enabled: boolean; focus: number }
export interface Mix { enabled: boolean; seconds: number; curve: 'linear' | 'equal-power'; bass: 'keep' | 'swap'; incomingStart: number; outgoingDb: number; incomingDb: number; bassPoint: number }
export const mixDefaults: Mix = {enabled:true,seconds:12,curve:'equal-power',bass:'keep',incomingStart:0,outgoingDb:0,incomingDb:0,bassPoint:50};
export type MetadataPatch = Partial<Pick<Track, 'title' | 'artist' | 'album'>>;
export const processingDefaults: Processing = { enabled: false, gains: Array(10).fill(0), preamp: 0, balance: 0, replaygain: 'off', crossfeed_enabled: false, crossfeed: .35, focus_enabled: false, focus: 0 };
export function availableQueue(queue:string[],current:number,available:Set<string>) {
  const entries=queue.map((id,index)=>({id,index})).filter(t=>available.has(t.id));
  const exact=entries.findIndex(t=>t.index===current);
  const after=entries.findIndex(t=>t.index>=current);
  return {ids:entries.map(t=>t.id),current:exact>=0?exact:after>=0?after:Math.max(0,entries.length-1),keptCurrent:exact>=0};
}
export function queueKeys(tracks:Track[]) {
  const seen=new Map<string,number>();
  return tracks.map(t=>{const ordinal=seen.get(t.id)||0;seen.set(t.id,ordinal+1);return JSON.stringify([t.id,ordinal]);});
}
export interface Session {
  appearance:Appearance;
  version: 1; layout: Layout; paneWidth: number; lens: 'tracks' | 'spines';
  source: string; search: string; scroll: number; railCollapsed: boolean; favorites: string[]; crate: string[];
  groupBy: 'none' | 'album' | 'artist'; details: boolean; ratings: Record<string, number>;
  playlists: Crate[]; activeCrate: string; bookmarkDetails: Record<string, Bookmark[]>;
  metadata: Record<string, MetadataPatch>; processing: Processing; mix: Mix;
  bookmarks: Record<string, number[]>; queue: string[]; current: number;
  position: number; volume: number; shuffle: boolean; repeat: Queue['repeat_mode'];
}
export const defaults: Session = {
  appearance:{...appearanceDefaults},
  version: 1, layout: 'studio', paneWidth: 340, lens: 'tracks', source: 'all', search: '',
  scroll: 0, railCollapsed: false, favorites: [], crate: [], bookmarks: {}, queue: [], current: 0,
  groupBy: 'none', details: false, ratings: {}, playlists: [], activeCrate: '', bookmarkDetails: {}, metadata: {}, processing: structuredClone(processingDefaults),
  position: 0, volume: .7, shuffle: false, repeat: 'Off', mix: {...mixDefaults},
};
export function restoreSession(value: unknown): Session {
  if (!value || typeof value !== 'object' || (value as Session).version !== 1) return structuredClone(defaults);
  const v = value as Partial<Session>;
  const ids = (x: unknown): string[] => Array.isArray(x) ? x.filter(i => typeof i === 'string') : [];
  const finite = (n: unknown, d: number, min: number, max: number) => typeof n === 'number' && Number.isFinite(n) ? Math.max(min, Math.min(max, n)) : d;
  const bookmarks: Record<string, number[]> = {};
  if (v.bookmarks && typeof v.bookmarks === 'object') for (const [id, pins] of Object.entries(v.bookmarks)) {
    if (Array.isArray(pins)) bookmarks[id] = pins.filter(n => typeof n === 'number' && Number.isFinite(n) && n >= 0).slice(0, 100);
  }
  const ratings: Record<string, number> = {}, metadata: Record<string, MetadataPatch> = {}, bookmarkDetails: Record<string, Bookmark[]> = {};
  if (v.ratings && typeof v.ratings === 'object') for (const [id, rating] of Object.entries(v.ratings)) ratings[id] = Math.round(finite(rating, 0, 0, 5));
  if (v.metadata && typeof v.metadata === 'object') for (const [id, patch] of Object.entries(v.metadata)) {
    if (patch && typeof patch === 'object') metadata[id] = Object.fromEntries(['title','artist','album'].flatMap(key => {
      const text = patch[key as keyof MetadataPatch]; return typeof text === 'string' && text.trim() ? [[key, text.trim().slice(0,300)]] : [];
    }));
  }
  if (v.bookmarkDetails && typeof v.bookmarkDetails === 'object') for (const [id, list] of Object.entries(v.bookmarkDetails)) {
    if (Array.isArray(list)) bookmarkDetails[id] = list.filter(b => b && typeof b.position === 'number' && Number.isFinite(b.position) && b.position >= 0).slice(0,100).map(b => ({ position: b.position, name: typeof b.name === 'string' ? b.name.slice(0,120) : '', note: typeof b.note === 'string' ? b.note.slice(0,1000) : '' }));
  }
  const playlists: Crate[] = [];
  if (Array.isArray(v.playlists)) for (const c of v.playlists.slice(0,100)) {
    if (!c || typeof c.id !== 'string' || !c.id || playlists.some(p => p.id === c.id) || typeof c.name !== 'string') continue;
    const rule = c.rule && typeof c.rule === 'object' ? { source: ['local','spotify'].includes(c.rule.source) ? c.rule.source : 'all', codec: ['lossless','FLAC','MP3','WAV','VORBIS'].includes(c.rule.codec) ? c.rule.codec : '', minRating: Math.round(finite(c.rule.minRating,0,0,5)), favorites: c.rule.favorites === true } : undefined;
    const description = typeof c.description === 'string' ? c.description.trim().slice(0, 500) : undefined;
    const color = typeof c.color === 'string' && /^#[0-9a-fA-F]{6}$/.test(c.color) ? c.color : undefined;
    const sortBy = typeof c.sortBy === 'string' && ['custom','title','artist','album','duration'].includes(c.sortBy) ? c.sortBy as Crate['sortBy'] : undefined;
    playlists.push({
      id: c.id,
      name: c.name.trim().slice(0,80) || 'Untitled playlist',
      ids: [...new Set(ids(c.ids))],
      ...(description ? {description} : {}),
      ...(color ? {color} : {}),
      ...(sortBy && sortBy !== 'custom' ? {sortBy} : {}),
      ...(rule ? {rule} : {}),
      ...(typeof c.capsule==='string'&&c.capsule.length<=2_000_000?{capsule:c.capsule}:{})
    });
  }
  if(ids(v.crate).length&&!playlists.some(p=>p.id==='saved-tracks'))playlists.unshift({id:'saved-tracks',name:'Saved tracks',ids:[...new Set(ids(v.crate))]});
  const p = v.processing;
  const processing: Processing = { enabled: p?.enabled === true, gains: Array.from({length:10}, (_,i) => finite(p?.gains?.[i],0,-12,12)), preamp: finite(p?.preamp,0,-24,6), balance: finite(p?.balance,0,-1,1), replaygain: p?.replaygain === 'track' || p?.replaygain === 'album' ? p.replaygain : 'off', crossfeed_enabled:p?.crossfeed_enabled===true, crossfeed:finite(p?.crossfeed,.35,0,1), focus_enabled:p?.focus_enabled===true, focus:finite(p?.focus,0,-1,1) };
  return { ...structuredClone(defaults),
    appearance:restoreAppearance(v.appearance),
    mix: {enabled:v.mix?.enabled !== false,seconds:finite(v.mix?.seconds,12,2,12),curve:v.mix?.curve === 'linear' ? 'linear' : 'equal-power',bass:v.mix?.bass === 'swap' ? 'swap' : 'keep',incomingStart:finite(v.mix?.incomingStart,0,0,30),outgoingDb:finite(v.mix?.outgoingDb,0,-12,0),incomingDb:finite(v.mix?.incomingDb,0,-12,0),bassPoint:finite(v.mix?.bassPoint,50,25,75)},
    groupBy: v.groupBy === 'album' || v.groupBy === 'artist' ? v.groupBy : 'none', details: v.details === true,
    ratings, playlists, bookmarkDetails, metadata, processing, activeCrate: playlists.some(c => c.id === v.activeCrate) ? v.activeCrate! : v.source==='crate'?'saved-tracks':'', 
    layout: ['crate', 'studio', 'theater', 'lyrics'].includes(v.layout!) ? v.layout! : 'studio',
    paneWidth: finite(v.paneWidth, 340, 280, 560), lens: v.lens === 'spines' ? 'spines' : 'tracks',
    source: ['all', 'local', 'favorites'].includes(v.source!) ? v.source! : 'all',
    search: typeof v.search === 'string' ? v.search.slice(0, 500) : '',
    scroll: finite(v.scroll, 0, 0, 1e8), railCollapsed: v.railCollapsed === true, favorites: ids(v.favorites), crate: ids(v.crate), bookmarks,
    queue: ids(v.queue), current: Math.floor(finite(v.current, 0, 0, 1e6)),
    position: finite(v.position, 0, 0, 1e10), volume: finite(v.volume, .7, 0, 1),
    shuffle: v.shuffle === true, repeat: ['Off', 'All', 'One'].includes(v.repeat!) ? v.repeat! : 'Off',
  };
}
export function mixEnvelope(position: number, curve: Mix['curve']) {
  const t = Math.max(0, Math.min(1, position));
  return curve === 'linear' ? [1-t,t] : [Math.cos(t*Math.PI/2),Math.sin(t*Math.PI/2)];
}
export function mixGains(position: number, settings: Mix) {
  if (!settings.enabled) return [1,0];
  return mixEnvelope(position,settings.curve).map((gain,i) => gain * 10**((i ? settings.incomingDb : settings.outgoingDb)/20));
}
export function formatTime(ms: number) {
  const s = Math.floor(Math.max(0, ms) / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}
export function filterTracks(tracks: Track[], source: string, query: string, favorites: string[], crate: string[]) {
  const favoriteSet = new Set(favorites), crateSet = new Set(crate);
  const tokens = query.toLowerCase().trim().split(/\s+/).filter(Boolean);
  if (!tokens.length && source === 'all') return tracks;
  return tracks.filter(t => {
    if (source === 'local' && t.source.type !== 'Local') return false;
    if (source === 'spotify' && t.source.type !== 'Spotify') return false;
    if (source === 'favorites' && !favoriteSet.has(t.id)) return false;
    if (source === 'crate' && !crateSet.has(t.id)) return false;
    if (!tokens.length) return true;
    const text = `${t.title} ${t.artist} ${t.album} ${t.codec} ${t.source.type}`.toLowerCase();
    return tokens.every(word => text.includes(word === 'flacs' ? 'flac' : word));
  });
}
export function windowRange(scroll: number, height: number, count: number, rowHeight = 48) {
  const start = Math.min(Math.max(0, count - 1), Math.max(0, Math.floor(scroll / rowHeight) - 5));
  return { start, end: Math.min(count, start + Math.ceil(height / rowHeight) + 10) };
}
export function drawerWindow(scroll: number, height: number, count: number, rowHeight: number, index: number, extra: number) {
  const edge = (index + 1) * rowHeight;
  const adjusted = index < 0 ? scroll : Math.min(scroll,edge) + Math.max(0,scroll-edge-extra);
  const range = windowRange(adjusted,height,count,rowHeight);
  return {...range,top:range.start*rowHeight+(index >= 0 && range.start > index ? extra : 0)};
}
export function moveQueue<T>(items: T[], from: number, to: number): T[] {
  const next = [...items];
  if (from < 0 || to < 0 || from >= next.length || to >= next.length) return next;
  next.splice(to, 0, next.splice(from, 1)[0]);
  return next;
}


export function crateTracks(tracks: Track[], crate: Crate | undefined, session: Session) {
  if (!crate) return tracks;
  let result: Track[];
  if (!crate.rule) {
    const byId = new Map(tracks.map(t => [t.id,t]));
    result = crate.ids.flatMap(id => byId.get(id) ? [byId.get(id)!] : []);
  } else {
    const r = crate.rule;
    const favorites = new Set(session.favorites);
    result = filterTracks(tracks, r.source, r.codec === 'lossless' ? '' : r.codec, session.favorites, []).filter(t =>
      (!r.favorites || favorites.has(t.id)) && (session.ratings[t.id] || 0) >= r.minRating &&
      (r.codec !== 'lossless' || ['FLAC','WAV','ALAC','APE'].includes(t.codec.toUpperCase())));
  }
  if (crate.sortBy === 'title') {
    return [...result].sort((a,b) => a.title.localeCompare(b.title));
  }
  if (crate.sortBy === 'artist') {
    return [...result].sort((a,b) => a.artist.localeCompare(b.artist) || a.title.localeCompare(b.title));
  }
  if (crate.sortBy === 'album') {
    return [...result].sort((a,b) => a.album.localeCompare(b.album) || a.title.localeCompare(b.title));
  }
  if (crate.sortBy === 'duration') {
    return [...result].sort((a,b) => a.duration_ms - b.duration_ms);
  }
  return result;
}
// Preserve the current contents of old rule-based lists when converting them to playlists.
export function materializePlaylists(tracks: Track[], session: Session): Crate[] {
  return session.playlists.map(list => {
    if (!list.rule) return list;
    return {id:list.id,name:/^Smart (crate|playlist)$/i.test(list.name) ? 'Playlist' : list.name,
      ids:[...new Set([...list.ids,...crateTracks(tracks,list,session).map(t=>t.id)])]};
  });
}
export function collectionSummary(tracks: Track[]) {
  const time = tracks.reduce((n,t) => n+t.duration_ms,0), bytes = tracks.reduce((n,t) => n+(t.file_size || 0),0);
  return `${tracks.length.toLocaleString()} tracks · ${time >= 3600000 ? Math.floor(time/3600000)+'h '+Math.floor(time%3600000/60000)+'m' : formatTime(time)}${bytes ? ' · '+formatBytes(bytes) : ''}`;
}
export function formatBytes(n: number) { return n >= 1024**3 ? (n/1024**3).toFixed(2)+' GB' : (n/1024**2).toFixed(1)+' MB'; }
export type LibraryRow = { kind: 'track'; key: string; track: Track; index: number } | { kind: 'group'; key: string; title: string; tracks: Track[] };
export function libraryRows(tracks: Track[], groupBy: Session['groupBy'], collapsed: Set<string>): LibraryRow[] {
  if (groupBy === 'none') return tracks.map((track,index) => ({kind:'track',key:track.id,track,index}));
  const groups = new Map<string,Track[]>();
  for (const t of tracks) { const key = groupBy === 'album' ? t.artist+' · '+t.album : t.artist; const group = groups.get(key); if (group) group.push(t); else groups.set(key,[t]); }
  let index = 0;
  return [...groups].flatMap(([title,items]) => {
    const key = 'group:'+title;
    const rows: LibraryRow[] = [{kind:'group',key,title,tracks:items}];
    if (!collapsed.has(key)) for (const track of items) rows.push({kind:'track',key:track.id,track,index:index++});
    return rows;
  });
}
