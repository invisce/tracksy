<script lang="ts">
  import { untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Play from '@lucide/svelte/icons/play';
  import Star from '@lucide/svelte/icons/star';
  import Power from '@lucide/svelte/icons/power';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Copy from '@lucide/svelte/icons/copy';
  import ArrowDownUp from '@lucide/svelte/icons/arrow-down-up';
  import Check from '@lucide/svelte/icons/check';
  import NumberControl from './NumberControl.svelte';
  import OverlapInspector from './OverlapInspector.svelte';
  import Soundstage from './Soundstage.svelte';
  import StereoStudio from './StereoStudio.svelte';
  import SoundProfiles from './SoundProfiles.svelte';
  import PocketStage from './PocketStage.svelte';
  import PlaylistTransfer from './PlaylistTransfer.svelte';
  import {responsePath} from '../lib/sound';
  import { native, chooseArtwork } from '../lib/client';
  import { formatTime, formatBytes, type MetadataPatch } from '../lib/model';
  import type { Workspace } from '../lib/workspace.svelte';
  import { panelFocus } from '../lib/focus';
  let { w, view, ids, onclose, wave = [], nextWave = [] }: { w: Workspace; view: 'crates'|'bookmarks'|'metadata'|'studio'|'overlap'; ids: string[]; onclose: () => void; wave?: number[][]; nextWave?:number[][] } = $props();
  const titles = {crates:'Playlist settings', bookmarks:'Bookmarks', metadata:'Track details', studio:'Audio studio', overlap:'Overlap'};
  const frequencies = ['31','63','125','250','500','1k','2k','4k','8k','16k'];
  const presets: Record<string,number[]> = {Flat:Array(10).fill(0),Warm:[3,2,1,0,-1,-1,0,1,0,-1],Vocal:[-2,-1,0,1,2,2,1,0,-1,-2]};
  let selected = $derived(ids.map(id => w.byId.get(id)).filter(t => !!t));
  let crate = $derived(w.session.playlists.find(c => c.id === w.session.activeCrate));
  let pins = $derived(w.selected ? w.session.bookmarks[w.selected.id] || [] : []);
  let bookmarks = $derived(pins.map((position,i) => w.session.bookmarkDetails[w.selected!.id]?.[i] || {position,name:'Bookmark '+(i+1),note:''}));
  let title = $state(''), artist = $state(''), album = $state(''), rating = $state(-1), writeFiles = $state(false), artworkPath = $state<string|null>(null), busy = $state(false), error = $state('');
  let draft = $state(untrack(() => structuredClone($state.snapshot(w.session.processing))));
  let eqCurve = $derived(responsePath(draft.gains));
  $effect(()=>{draft=structuredClone($state.snapshot(w.session.processing));});
  $effect(() => { const single = selected.length === 1 ? selected[0] : null; title = single?.title || ''; artist = single?.artist || ''; album = single?.album || ''; rating = single ? w.session.ratings[single.id] || 0 : -1; });
  function updateBookmark(index: number, field: 'name'|'note', value: string) {
    if (!w.selected) return;
    w.session.bookmarkDetails[w.selected.id] = bookmarks.map((b,i) => i === index ? {...b,[field]:value} : {...b}); w.persist();
  }
  function removeBookmark(index: number) {
    if (!w.selected) return;
    const id = w.selected.id;
    w.session.bookmarkDetails[id] = bookmarks.filter((_,i) => i !== index);
    w.session.bookmarks[id] = pins.filter((_,i) => i !== index); w.persist();
  }
  async function save() {
    const patch: MetadataPatch = {};
    if (title.trim()) patch.title = title.trim(); if (artist.trim()) patch.artist = artist.trim(); if (album.trim()) patch.album = album.trim();
    if (!Object.keys(patch).length && !artworkPath && rating < 0) { error = 'Enter a field or choose a rating.'; return; }
    const chosenRating = rating;
    busy = true; error = '';
    const ok = await w.editMetadata(ids,patch,artworkPath,writeFiles);
    if (ok && chosenRating >= 0) w.rate(ids,chosenRating);
    busy = false; if (ok) onclose(); else error = w.message;
  }
  async function apply() { if (!await w.setProcessing($state.snapshot(draft))) draft = structuredClone($state.snapshot(w.session.processing)); }
</script>

<section class="workbench" class:sound-workbench={view === 'studio'} class:compact-workbench={view === 'crates'} aria-label={titles[view]} use:panelFocus>
  <header>
    <div>
      <span class="view-label">{view === 'crates' ? (crate ? `${crate.ids.length} ${crate.ids.length === 1 ? 'track' : 'tracks'}${crate.ids.length ? ' · ' + formatTime(crate.ids.reduce((acc, id) => acc + (w.byId.get(id)?.duration_ms || 0), 0)) : ''}` : 'Playlists') : (view === 'studio' || view === 'overlap' ? 'Audio tools' : 'Collection tools')}</span>
      <h2>{view === 'crates' ? (crate ? (crate.name || 'Untitled playlist') : 'Playlists') : titles[view]}</h2>
    </div>
    <div class="workbench-header-actions">
      {#if view === 'crates'}<button class="compact-add-btn" onclick={()=>w.createCrate(ids)}>+ Playlist</button>{/if}
      <button class="panel-close" aria-label="Close tools" onclick={onclose}><X size={20}/></button>
    </div>
  </header>
  {#if view === 'crates'}
    {#if crate}
      <div class="crate-compact">
        <div class="playlist-fields-grid">
          <label class="field-item">
            <span>Name</span>
            <input aria-label="Playlist name" maxlength="80" bind:value={crate.name} placeholder="Playlist name" oninput={() => w.persist()}/>
          </label>
          <label class="field-item">
            <span>Description</span>
            <input aria-label="Playlist description" maxlength="200" bind:value={crate.description} placeholder="Optional note or mood…" oninput={() => w.persist()}/>
          </label>
        </div>

        <div class="playlist-variables-row">
          <div class="variable-item">
            <span class="variable-title">Color</span>
            <div class="color-swatches" role="group" aria-label="Playlist theme color">
              {#each [
                { hex: '', label: 'Default' },
                { hex: '#ffb7c5', label: 'Pink' },
                { hex: '#ff7b72', label: 'Coral' },
                { hex: '#fbbf24', label: 'Amber' },
                { hex: '#34d399', label: 'Emerald' },
                { hex: '#38bdf8', label: 'Sky' },
                { hex: '#a78bfa', label: 'Violet' }
              ] as swatch}
                <button
                  type="button"
                  class="color-dot-btn"
                  class:active={(crate.color || '') === swatch.hex}
                  style:background={swatch.hex || 'var(--accent)'}
                  title={swatch.label}
                  aria-label={swatch.label}
                  onclick={() => { crate.color = swatch.hex; w.persist(); }}
                >
                  {#if (crate.color || '') === swatch.hex}<Check size={11} strokeWidth={3} />{/if}
                </button>
              {/each}
            </div>
          </div>

          <label class="variable-item compact-select-label">
            <span class="variable-title"><ArrowDownUp size={12}/> Sort</span>
            <select aria-label="Sort order" value={crate.sortBy || 'custom'} onchange={(e) => { crate!.sortBy = e.currentTarget.value as any; w.persist(); }}>
              <option value="custom">Manual</option>
              <option value="title">Title (A–Z)</option>
              <option value="artist">Artist</option>
              <option value="album">Album</option>
              <option value="duration">Duration</option>
            </select>
          </label>

          <div class="crate-actions-inline">
            <button class="primary" disabled={!crate.ids.length} onclick={()=>{ const first = w.byId.get(crate!.ids[0]); if(first) void w.replaceQueue(crate!.ids, 0, 0, true); }}>
              <Play size={13} fill="currentColor"/> Play
            </button>
            <button class="secondary-action-btn" onclick={()=>w.duplicateCrate(crate!.id)}>
              <Copy size={13}/> Duplicate
            </button>
            {#if crate.ids.length}
              <button class="secondary-action-btn" onclick={()=>w.clearCrate(crate!.id)}>Clear</button>
            {/if}
            <button class="danger-link" onclick={()=>w.deleteCrate(crate!.id)}>
              <Trash2 size={13}/> Delete
            </button>
          </div>
        </div>

        <details class="capsule-accordion">
          <summary><span>Export / Import</span></summary>
          <PlaylistTransfer {w} list={crate}/>
        </details>
      </div>
    {:else}
      <div class="empty-crate-state">
        <p class="tool-description">No playlist selected. Create one or click the edit icon beside a playlist in the sidebar.</p>
      </div>
    {/if}
  {:else if view === 'metadata'}
    <p class="tool-description">{selected.length} selected track{selected.length === 1 ? '' : 's'}. {selected.length > 1 ? 'Only filled fields change; leave a field blank to keep its existing values.' : 'Edit your library details and optional file tags.'}</p>
    <div class="metadata-fields"><label>Title<input aria-label="Track title" maxlength="300" placeholder="Leave unchanged" bind:value={title}/></label><label>Artist<input aria-label="Track artist" maxlength="300" placeholder="Leave unchanged" bind:value={artist}/></label><label>Album<input aria-label="Track album" maxlength="300" placeholder="Leave unchanged" bind:value={album}/></label></div>
    <div class="metadata-actions"><div class="star-editor" aria-label="Track rating">{#each [1,2,3,4,5] as star}<button class:liked={rating >= star} aria-label={'Rate '+star+' stars'} aria-pressed={rating === star} onclick={() => rating = star}><Star size={21} fill={rating >= star ? 'currentColor' : 'none'}/></button>{/each}<button onclick={() => rating = 0}>Clear rating</button></div><button disabled={!native || busy} onclick={async () => artworkPath = await chooseArtwork()}>Choose cover</button>{#if artworkPath}<small>New cover selected</small>{/if}</div>
    {#if selected.length === 1}<p class="file-information">{selected[0].codec} · {selected[0].sample_rate/1000} kHz · {selected[0].bit_depth || '—'}-bit{selected[0].file_size ? ' · '+formatBytes(selected[0].file_size) : ''}<br/>{selected[0].source.type === 'Local' ? selected[0].source.data.path : 'Spotify'}</p>{/if}
    <label class="check-label"><input type="checkbox" bind:checked={writeFiles} disabled={!native || selected.some(t => t.source.type !== 'Local')}/>Also write tags into the local audio files</label>
    <p class="tool-description">{native ? 'File-tag writes keep an original backup in Tracksy’s tag-backups folder. Library-only edits leave audio files unchanged.' : 'Preview library edits are saved here. File tags and cover imports are available in the desktop app.'}</p>
    <div class="tool-footer">{#if error}<p role="alert">{error}</p>{/if}<button class="primary" disabled={busy || !selected.length} onclick={save}>{busy ? 'Saving…' : 'Save details'}</button></div>
  {:else if view === 'bookmarks'}
    <div class="bookmark-heading"><p class="tool-description">{w.selected?.title || 'Select a track'}</p><button disabled={!w.selected} onclick={() => w.bookmark()}>+ Bookmark at {formatTime(w.position)}</button></div>
    {#if !bookmarks.length}<p class="tool-description">Bookmark the current position with B. Add a name or note below.</p>{/if}
    <div class="bookmark-list">{#each bookmarks as bookmark,i}<div class="bookmark-row"><button aria-label={'Seek to '+bookmark.name} onclick={() => w.control('seek',bookmark.position)}><Play size={14}/><time>{formatTime(bookmark.position)}</time></button><label><span class="sr-only">Bookmark name {i+1}</span><input aria-label={'Bookmark name '+(i+1)} maxlength="120" value={bookmark.name} oninput={e => updateBookmark(i,'name',e.currentTarget.value)}/></label><label><span class="sr-only">Bookmark note {i+1}</span><input aria-label={'Bookmark note '+(i+1)} placeholder="Note" maxlength="1000" value={bookmark.note} oninput={e => updateBookmark(i,'note',e.currentTarget.value)}/></label><button aria-label={'Remove bookmark '+(i+1)} onclick={() => removeBookmark(i)}><X size={16}/></button></div>{/each}</div>
  {:else if view === 'overlap'}
    <OverlapInspector current={w.selected} next={w.byId.get(w.queue[w.current+1])} {wave} {nextWave} settings={w.session.mix} {native} onchange={settings => { void w.setMix(settings); }}/>
  {:else}
    <div class="eq-console" class:bypassed={!draft.enabled}>
    <div class="studio-heading"><div class="eq-title"><strong>Equalizer</strong><span>10 bands · Stereo</span></div><label class="eq-power" class:on={draft.enabled}><Power size={16}/><input class="sr-only" type="checkbox" aria-label="10-band equalizer" bind:checked={draft.enabled} onchange={apply}/><span>{draft.enabled ? 'On' : 'Off'}</span></label></div>
    <div class="eq-preset-row"><span>Presets</span><div class="studio-presets">{#each Object.keys(presets) as preset}<button aria-pressed={draft.gains.every((g,i) => g === presets[preset][i])} onclick={() => { draft.gains = [...presets[preset]]; apply(); }}>{preset}</button>{/each}</div><small>Tonal shape · ±12 dB</small></div>
    <div class="eq-graph"><div class="eq-axis"><span>+12</span><span>0 dB</span><span>−12</span></div><div class="eq-plot">
      <svg viewBox="0 0 1000 200" preserveAspectRatio="none" aria-hidden="true"><defs><linearGradient id="eq-ink"><stop stop-color="var(--accent)"/><stop offset="1" stop-color="var(--accent)"/></linearGradient><linearGradient id="eq-fill" x1="0" y1="0" x2="0" y2="1"><stop stop-color="var(--accent)" stop-opacity=".2"/><stop offset="1" stop-color="var(--accent)" stop-opacity="0"/></linearGradient></defs>{#each [38,69,100,131,162] as y}<path class:zero={y === 100} class="eq-grid" d={'M0 '+y+'H1000'}/>{/each}<path d={eqCurve+' L950,200 L50,200Z'} fill="url(#eq-fill)"/><path class="eq-curve" d={eqCurve}/></svg>
      <div class="eq-bands">{#each frequencies as hz,i}<NumberControl label={'EQ '+hz+' Hz'} value={draft.gains[i]} min={-12} max={12} step={0.1} unit="dB" onvalue={v=>{draft.gains[i]=v;apply();}}/>{/each}</div>
    </div></div><div class="eq-regions"><span>Sub & bass</span><span>Body</span><span>Presence</span><span>Air</span></div>
    </div>
    <div class="studio-options"><NumberControl label="Preamp" value={draft.preamp} min={-24} max={6} step={0.5} unit="dB" onvalue={value => { draft.preamp = value; apply(); }}/><NumberControl label="Stereo balance" hint="− Left · 0 Center · + Right" value={Math.round(draft.balance*100)} min={-100} max={100} step={5} unit="%" onvalue={value => { draft.balance = value/100; apply(); }}/><fieldset><legend>ReplayGain <button class="reset-setting" aria-label="Reset ReplayGain" title="Reset to Off" onclick={() => { draft.replaygain = 'off'; apply(); }}><RotateCcw size={13}/></button></legend>{#each ['off','track','album'] as mode}<button class:active={draft.replaygain === mode} onclick={() => { draft.replaygain = mode as typeof draft.replaygain; apply(); }}>{mode}</button>{/each}</fieldset></div>
    <p class="tool-description">{native ? 'ReplayGain reads embedded tags, with peak protection. Album mode falls back to track tags; missing tags use unity gain. EQ boosts reserve automatic headroom.' : 'Preview settings only. EQ, balance, and tagged ReplayGain processing run in the desktop audio engine.'}</p>
    <Soundstage gains={w.session.processing.gains} onchange={gains=>{draft.gains=gains;draft.enabled=true;apply();}}/>
    <StereoStudio settings={draft} {native} onchange={settings=>{draft=settings;void apply();}}/>
    <SoundProfiles {w}/>
    <PocketStage/>
  {/if}
</section>
