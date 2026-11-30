<script lang="ts">
  import {activeLine,type Lyrics} from '../lib/lyrics';
  let {lyrics,position}:{lyrics:Lyrics;position:number}=$props();
  let current=$derived(lyrics.lines[activeLine(lyrics.lines,position)]);
</script>
{#if lyrics.source || lyrics.status==='plain' || lyrics.status==='synced'}
  <div class="lyrics-details" aria-label="Lyrics details"><span>{lyrics.source}{lyrics.cached?' · Saved offline':''}{lyrics.status==='plain'?' · Text only':lyrics.status==='synced'?' · '+(current?.words.length?'Word timed':'Line timed'):''}</span>{#if lyrics.message && lyrics.status!=='error' && lyrics.status!=='missing'}<small>{lyrics.message}</small>{/if}</div>
{/if}
<style>
  .lyrics-details{margin-top:7px;font-size:11px;color:#8f9aaf;line-height:1.5;text-align:left}.lyrics-details small{display:block;font-size:10px;color:#a1acbc}
</style>
