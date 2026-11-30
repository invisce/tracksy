import { defaults, restoreSession, availableQueue, loopPosition, materializePlaylists, type PhraseLoop, type Track, type Session, type Playback, type MetadataPatch, type Processing, type Crate, type Mix } from './model';
import { demoTracks } from './demo';
import * as client from './client';

export class Workspace {
  session = $state<Session>(structuredClone(defaults));
  tracks = $state.raw<Track[]>([]);
  queue = $state<string[]>([]);
  current = $state(0);
  playback = $state<Playback>({ status: 'Stopped', position_ms: 0, duration_ms: 0, volume: .7 });
  position = $state(0);
  flowing = $state(false);
  phraseLoop = $state<PhraseLoop | null>(null);
  ready = $state(false);
  resumed = false;
  message = $state('');
  importing = $state(false);
  anchor = 0;
  anchorTime = performance.now();
  timer: ReturnType<typeof setTimeout> | undefined;
  messageTimer: ReturnType<typeof setTimeout> | undefined;
  private processingRevision = 0;
  private processingPending = $state(0);
  private processingAccepted: Processing | undefined;
  get soundPending() { return this.processingPending > 0; }
  byId = $derived(new Map(this.tracks.map(t => [t.id, t])));
  selected = $derived(this.byId.get(this.queue[this.current]) ?? null);

  notify(text: string) {
    this.message = text;
    clearTimeout(this.messageTimer);
    this.messageTimer = setTimeout(() => this.message = '', 6000);
  }
  async init() {
    let migratedPlaylists = false;
    try {
      if (client.native) {
        const data = await client.boot();
        this.tracks = data.tracks;
        this.session = restoreSession(data.session);
        this.resumed = (data.session as {version?:number} | null)?.version === 1;
      } else {
        const count = new URLSearchParams(location.search).has('stress') ? 10000 : 12;
        this.tracks = demoTracks(count);
        let saved: unknown;
        try { saved = JSON.parse(localStorage.getItem(client.previewStorageKey) || 'null'); } catch { saved = null; }
        this.session = restoreSession(saved);
        this.resumed = (saved as {version?:number} | null)?.version === 1;
        if (Object.keys(this.session.metadata).length) this.tracks = this.tracks.map(t => this.session.metadata[t.id] ? {...t,...this.session.metadata[t.id]} : t);
        if (!this.session.queue.length) {
          this.session.queue = [2, 5, 3, 7, 0, 1].map(i => this.tracks[i].id);
          this.session.favorites = ['preview-0', 'preview-2', 'preview-7'];
          this.session.position = 84000;
        }
      }
      migratedPlaylists = this.session.playlists.some(list=>!!list.rule);
      this.session.playlists = materializePlaylists(this.tracks, this.session);
      const ids = new Set(this.tracks.map(t => t.id));
      const restored=availableQueue(this.session.queue,this.session.current,ids);
      this.queue=restored.ids;this.current=restored.current;
      this.clock({ status: this.queue.length ? 'Paused' : 'Stopped', position_ms: Math.min(restored.keptCurrent?this.session.position:0,this.selected?.duration_ms ?? 0), duration_ms: this.selected?.duration_ms ?? 0, volume: this.session.volume },false,!client.native);
      if (client.native) {
        await client.processing(this.session.processing);
        await client.mixing(this.session.mix);
      }
      if (client.native && this.queue.length) {
        await client.setQueue(this.queue, this.current, this.position, false, this.session.activeCrate,true,{shuffle:this.session.shuffle,repeat:this.session.repeat});
        await client.command('volume', this.session.volume);
      }
    } catch (e) { this.notify(`Could not restore workspace: ${e}`); }
    this.ready = true;
    if(migratedPlaylists)this.persist();
  }
  clock(p: Playback, heartbeat = false, advancing = true) {
    const now=performance.now(),elapsed=client.native?Math.min(120,now-this.anchorTime):now-this.anchorTime;
    const predicted=loopPosition(this.anchor+(this.playback.status==='Playing' && this.flowing?elapsed:0),this.phraseLoop);
    const correction=p.position_ms-predicted;
    this.anchor=heartbeat && advancing && this.flowing && p.status==='Playing' && this.playback.status==='Playing' && Math.abs(correction)<150 ? predicted+correction*.2 : p.position_ms;
    this.anchor=loopPosition(this.anchor,this.phraseLoop);
    this.playback=p;this.flowing=advancing;this.anchorTime=now;this.position=Math.min(p.duration_ms,Math.max(0,this.anchor));
  }
  tick(now: number) {
    const elapsed=client.native?Math.min(120,now-this.anchorTime):now-this.anchorTime;
    this.position = Math.min(this.playback.duration_ms, loopPosition(this.anchor + (this.playback.status === 'Playing' && this.flowing ? elapsed : 0),this.phraseLoop));
    if (!client.native && this.playback.status === 'Playing' && this.position >= this.playback.duration_ms) this.clock({ ...this.playback, status: 'Paused', position_ms: this.position });
  }
  async control(action: string, value?: unknown) {
    if (!this.selected && !['volume', 'shuffle', 'repeat'].includes(action)) return;
    try {
      if (client.native) await client.command(action, value);
      else {
        if (action === 'seek') this.phraseLoop = null;
        if (action === 'toggle') this.clock({ ...this.playback, status: this.playback.status === 'Playing' ? 'Paused' : 'Playing', position_ms: this.position });
        if (action === 'stop') this.clock({...this.playback,status:'Stopped',position_ms:0});
        if (action === 'seek') this.clock({ ...this.playback, position_ms: Number(value) });
        if (action === 'volume') this.playback = { ...this.playback, volume: Number(value) };
        if (action === 'next' || action === 'previous') {
          const next = Math.max(0, Math.min(this.queue.length - 1, this.current + (action === 'next' ? 1 : -1)));
          this.current = next;
          this.clock({ ...this.playback, position_ms: 0, duration_ms: this.selected?.duration_ms ?? 0 });
        }
      }
      if (action === 'loop') {
        this.phraseLoop = value as PhraseLoop | null;
        if (!client.native) this.clock({...this.playback,position_ms:this.phraseLoop?.startMs ?? this.position});
      }
      if (['seek','stop','next','previous'].includes(action)) this.phraseLoop = null;
      if (action === 'volume') this.session.volume = Number(value);
      if (action === 'shuffle') this.session.shuffle = Boolean(value);
      if (action === 'repeat') this.session.repeat = value as Session['repeat'];
      this.persist();
    } catch (e) { this.notify(`Playback: ${e}`); }
  }
  async replaceQueue(ids: string[], current = 0, position = 0, playing = false, restoreSound = false) {
    try {
      if (client.native) await client.setQueue(ids, current, Math.floor(position), playing, this.session.activeCrate, restoreSound,restoreSound?{shuffle:this.session.shuffle,repeat:this.session.repeat}:undefined);
      this.phraseLoop = null;
      this.queue = ids; this.current = current;
      this.clock({ ...this.playback, status: playing ? 'Playing' : 'Paused', position_ms: position, duration_ms: this.selected?.duration_ms ?? 0 },false,!client.native);
      this.persist();
      return true;
    } catch (e) { this.notify(`Queue: ${e}`); return false; }
  }
  async play(track: Track, list: Track[]) { await this.replaceQueue(list.map(t => t.id), Math.max(0, list.findIndex(t => t.id === track.id)), 0, true); }
  async editQueue(ids: string[], current: number) {
    if (!this.selected || ids[current] !== this.selected.id) return this.replaceQueue(ids,current,this.position,this.playback.status === 'Playing');
    try {
      if (client.native) await client.setQueue(ids,current,0,false,this.session.activeCrate,false,undefined,true);
      this.queue = ids; this.current = current; this.persist();
      return true;
    } catch (e) { this.notify(`Queue: ${e}`); return false; }
  }
  async enqueue(track: Track, next = false) {
    if (!next && this.queue.includes(track.id)) { this.notify('Already in your queue'); return; }
    const ids = [...this.queue];
    const existing = ids.indexOf(track.id,this.current+1);
    if (next && existing !== -1) ids.splice(existing,1);
    ids.splice(next ? this.current + 1 : ids.length, 0, track.id);
    if (await this.editQueue(ids, this.current)) {
      this.notify(`${track.title} · ${next ? 'playing next' : 'added to queue'}`);
    }
  }
  favorite(id: string) {
    this.session.favorites = this.session.favorites.includes(id) ? this.session.favorites.filter(i => i !== id) : [...this.session.favorites, id]; this.persist();
  }
  crate(value: string | string[]) {
    const ids=(Array.isArray(value)?value:[value]).filter(id=>this.byId.has(id));
    if(!ids.length)return;
    this.session.crate = [...new Set([...this.session.crate,...ids])];
    const saved=this.session.playlists.find(p=>p.id==='saved-tracks');
    if(saved)saved.ids=[...new Set([...saved.ids,...ids])];
    else this.session.playlists=[...this.session.playlists,{id:'saved-tracks',name:'Saved tracks',ids:[...this.session.crate]}];
    this.persist(); this.notify('Saved to Saved tracks');
  }
  createCrate(ids: string[] = []) {
    if (this.session.playlists.length >= 100) { this.notify('You can keep up to 100 playlists'); return; }
    const count = this.session.playlists.filter(c => c.id !== 'saved-tracks').length + 1;
    const crate: Crate = { id: crypto.randomUUID(), name: `Playlist ${count}`, ids: [...new Set(ids)] };
    this.session.playlists = [...this.session.playlists,crate]; this.session.activeCrate = crate.id; this.session.source = 'all'; this.session.scroll = 0; this.persist();
  }
  deleteCrate(id: string) {
    const target = this.session.playlists.find(c => c.id === id);
    if (!target) return;
    this.session.playlists = this.session.playlists.filter(c => c.id !== id);
    if (this.session.activeCrate === id) {
      this.session.activeCrate = '';
      this.session.source = 'all';
      this.session.scroll = 0;
    }
    this.persist();
    this.notify(`Deleted ${target.name}`);
  }
  removeFromCrate(id: string, trackIds: string[]) {
    const c = this.session.playlists.find(p => p.id === id);
    if (!c) return;
    const removeSet = new Set(trackIds);
    c.ids = c.ids.filter(i => !removeSet.has(i));
    this.persist();
    this.notify(`Removed from ${c.name}`);
  }
  clearCrate(id: string) {
    const c = this.session.playlists.find(p => p.id === id);
    if (!c) return;
    c.ids = [];
    this.persist();
    this.notify(`Cleared all songs from ${c.name}`);
  }
  duplicateCrate(id: string) {
    const c = this.session.playlists.find(p => p.id === id);
    if (!c) return;
    if (this.session.playlists.length >= 100) { this.notify('You can keep up to 100 playlists'); return; }
    const copy: Crate = {
      ...structuredClone($state.snapshot(c)),
      id: crypto.randomUUID(),
      name: `${c.name} (Copy)`
    };
    this.session.playlists = [...this.session.playlists, copy];
    this.session.activeCrate = copy.id;
    this.session.source = 'all';
    this.persist();
    this.notify(`Duplicated ${c.name}`);
  }
  saveToCrate(id: string, ids: string[]) {
    const c = this.session.playlists.find(c => c.id === id);
    if (!c) return;
    const available=ids.filter(id=>this.byId.has(id));
    if(!available.length)return;
    c.ids = [...new Set([...c.ids,...available])]; this.persist(); this.notify('Saved to '+c.name);
  }
  rate(ids: string[], rating: number) { for (const id of ids) this.session.ratings[id] = Math.max(0,Math.min(5,Math.round(rating))); this.persist(); }
  async editMetadata(ids: string[], patch: MetadataPatch, artworkPath: string | null, writeFiles: boolean) {
    try {
      if (client.native) {
        const result = await client.metadata(ids,patch,artworkPath,writeFiles);
        const updates = new Map(result.tracks.map(t => [t.id,t])); this.tracks = this.tracks.map(t => updates.get(t.id) || t);
        this.notify(`${result.tracks.length} tracks updated${result.errors.length ? ' · '+result.errors.join('; ') : ''}`);
        return result.errors.length === 0;
      }
      for (const id of ids) this.session.metadata[id] = {...this.session.metadata[id],...patch};
      this.tracks = this.tracks.map(t => ids.includes(t.id) ? {...t,...patch} : t); this.persist(); this.notify('Preview library details saved'); return true;
    } catch(e) { this.notify('Metadata could not be saved: '+e); return false; }
  }
  async setProcessing(settings: Processing) {
    if (this.processingPending++ === 0) this.processingAccepted = structuredClone($state.snapshot(this.session.processing));
    const revision = ++this.processingRevision;
    try {
      const submitted = structuredClone($state.snapshot(settings));
      if (client.native) await client.processing(submitted);
      this.processingAccepted = submitted;
      if (revision === this.processingRevision) { this.session.processing = structuredClone(submitted); this.persist(); }
      return true;
    } catch(e) {
      if (revision === this.processingRevision) this.session.processing = structuredClone(this.processingAccepted!);
      this.notify('Audio settings could not be applied: '+e); return false;
    } finally { this.processingPending--; }
  }
  async setMix(settings: Mix) {
    try { if (client.native) await client.mixing(settings); this.session.mix=structuredClone(settings); this.persist(); return true; }
    catch(e) { this.notify('Mix settings could not be applied: '+e); return false; }
  }
  bookmark() {
    if (!this.selected) return;
    const id = this.selected.id;
    const old = this.session.bookmarks[id] || [];
    const details = old.map((position,i) => this.session.bookmarkDetails[id]?.[i] || {position,name:'Bookmark '+(i+1),note:''});
    this.session.bookmarks[id] = [...old, Math.floor(this.position)].slice(-100);
    this.session.bookmarkDetails[id] = [...details, {position:Math.floor(this.position),name:'Bookmark '+this.session.bookmarks[id].length,note:''}].slice(-100);
    this.persist(); this.notify(`Bookmark saved · ${Math.floor(this.position / 1000)}s`);
  }
  async import(directory=false) {
    if(this.importing)return;
    if (!client.native) { this.notify('File import is available in the desktop app. This preview uses an illustrative library.'); return; }
    this.importing = true;
    try {
      const result = await client.importFiles(directory);
      if (result) {
        const merged = new Map(this.tracks.map(t => [t.id, t]));
        result.tracks.forEach(t => merged.set(t.id, t)); this.tracks = [...merged.values()];
        this.notify(`${result.tracks.length} tracks imported${result.errors.length ? ` · ${result.errors.length} could not be read: ${result.errors[0]}` : ''}`);
      }
    } catch (e) { this.notify(`Import failed: ${e}`); }
    this.importing = false;
  }
  snapshot(): Session {
    return { ...$state.snapshot(this.session), queue: [...this.queue], current: this.current, position: Math.floor(this.position), volume: this.playback.volume };
  }
  persist() {
    if (!this.ready) return;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.flush(), 250);
  }
  async flush() {
    if (!this.ready) return false;
    clearTimeout(this.timer);
    try { await client.saveSession(this.snapshot()); return true; } catch (e) { this.notify(`Workspace could not be saved: ${e}`); return false; }
  }
}


