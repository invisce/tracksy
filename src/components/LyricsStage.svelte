<script lang="ts">
  import { activeLine, lineWords, wordProgress, type Lyrics } from '../lib/lyrics';
  let { lyrics, position, fullscreen=false, onseek, onretry }: {lyrics:Lyrics;position:number;fullscreen?:boolean;onseek:(n:number)=>void;onretry:()=>void}=$props();
  let index=$derived(activeLine(lyrics.lines,position));
  let current=$derived(lyrics.lines[index]);
  let gap=$derived(lyrics.status==='synced' && (!current?.text.trim() || position >= current.end));
  let start=$derived(Math.max(0,index-2));
  let visible=$derived(lyrics.lines.slice(start,start+5));
  let heights=$state<Record<number,number>>({});
  function measureLine(node:HTMLElement,start:number) {
    const measure=()=>{const height=node.offsetHeight;if(heights[start]!==height)heights[start]=height;};
    const observer=new ResizeObserver(measure);observer.observe(node);measure();
    return {destroy(){observer.disconnect();delete heights[start];}};
  }
  let offsets=$derived.by(()=>{
    const scale=fullscreen ? .68 : .82,gap=fullscreen?18:11,result=new Map<number,number>();
    const height=(at:number)=>(heights[lyrics.lines[at]?.start] || (fullscreen?70:30))*(at===index?1:scale);
    let at=0;result.set(index,0);
    for(let i=index+1;i<start+visible.length;i++){at+=(height(i-1)+height(i))/2+gap;result.set(i,at);}
    at=0;for(let i=index-1;i>=start;i--){at-=(height(i+1)+height(i))/2+gap;result.set(i,at);}
    return result;
  });
</script>
<div class="lyric-body" aria-busy={lyrics.status==='loading'}>
 <div class="lyric-content">
  {#if lyrics.status==='synced'}
    <div class="lyric-lines" class:in-gap={gap}>
      {#each visible as line,i (line.start)}
        {@const distance=start+i-index}
        {@const words=lineWords(line)}
        <button use:measureLine={line.start} class="lyric-line" style:--lyric-y={(offsets.get(start+i) || 0)+'px'} style:--lyric-scale={distance===0?1:fullscreen ? .68 : .82} class:lyric-active={distance===0 && !gap} class:lyric-past={distance<0} class:lyric-next={distance===1} class:lyric-distant={distance>1 || distance < -1} tabindex={Math.abs(distance)<=1?0:-1} aria-current={distance===0?'true':undefined} aria-label={'Seek to lyric at '+Math.floor(line.start/1000)+' seconds: '+(line.text || 'Instrumental')} onclick={()=>onseek(line.start)} dir="auto">
          {#if words.length}{#each words as word}{@const p=distance===0?wordProgress(word,position):0}{@const lift=distance===0&&p>0&&p<1?Math.sin(p*Math.PI):0}<span class="timed-word" class:singing={distance===0&&p>0&&p<1} class:sung={distance===0&&p>=1} style:--word-progress={p*100+'%'} style:--word-lift={lift.toFixed(3)}>{word.text}</span>{/each}{:else}{line.text || '•••'}{/if}
        </button>
      {/each}
    </div>
    {#if gap}<span class="lyric-gap">{index<0?'Words begin in ':lyrics.lines[index+1]?'Instrumental · ':'Instrumental'}{#if lyrics.lines[index+1]}{Math.max(0,Math.ceil((lyrics.lines[index+1].start-position)/1000))}s{/if}</span>{/if}
  {:else if lyrics.status==='plain'}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (Scrollable lyrics need keyboard focus and native Space scrolling.) -->
    <div class="plain-lyrics" dir="auto" tabindex="0" role="region" aria-label="Unsynced lyrics" onkeydown={e=>{if(e.key===' ')e.stopPropagation();}}>{lyrics.plain}</div>
  {:else}
    <div class="lyrics-unavailable" role="status"><p>{lyrics.status==='loading'?'Loading lyrics…':lyrics.status==='instrumental'?'Instrumental':lyrics.status==='error'?'Lyrics unavailable':'No lyrics found.'}</p><small>{lyrics.message || (lyrics.status==='instrumental'?'This track is marked instrumental.':lyrics.status==='missing'?'':'')}</small>{#if lyrics.status==='error' || lyrics.status==='missing'}<button class="lyrics-retry" onclick={onretry}>Try again</button>{/if}</div>
  {/if}
 </div>
</div>

<style>
  .lyric-body{position:relative;display:flex;flex-direction:column;flex:1;min-height:0;overflow:hidden;isolation:isolate}
  .lyric-content{position:relative;display:flex;flex-direction:column;flex:1;min-height:0;overflow:hidden}
  .lyric-lines{min-height:0;position:relative;z-index:1;overflow:hidden;flex:1;padding:0}
  .lyric-line{position:absolute;top:50%;left:0;width:100%;box-sizing:border-box;display:block;text-align:left;font-size:clamp(15px,1.5vw,22px);line-height:1.4;font-weight:560;white-space:pre-wrap;overflow-wrap:anywhere;padding:6px 12px;min-height:28px;border-radius:4px;transform:translateY(calc(-50% + var(--lyric-y))) scale(var(--lyric-scale));transition:transform 420ms cubic-bezier(.22,1,.36,1),color 380ms,filter 380ms,opacity 380ms;transform-origin:left center}
  .lyric-active{color:#fff2e9;opacity:1}.lyric-line:not(.lyric-active){color:#a2abba;opacity:.38}.lyric-line:hover{filter:none;color:#d8c1b3;opacity:1}
  .timed-word{display:inline-block;white-space:pre-wrap;will-change:transform,filter;transition:transform 140ms cubic-bezier(.22,1,.36,1),filter 180ms ease}
  .lyric-active .timed-word{color:rgba(255,242,233,.36)}
  .lyric-active .timed-word.singing{--edge:clamp(0%,calc(var(--word-progress) + 16%),100%);background:linear-gradient(90deg,var(--accent) max(0%,calc(var(--word-progress) - 10%)),#fff8f4 var(--word-progress),rgba(255,242,233,.36) var(--edge));background-clip:text;-webkit-background-clip:text;-webkit-text-fill-color:transparent;transform:translateY(calc(-2.5px * var(--word-lift,0))) scale(calc(1 + 0.065 * var(--word-lift,0)));filter:drop-shadow(0 0 calc(12px * var(--word-lift,0)) rgb(var(--accent-rgb,255 183 197) / calc(0.62 * var(--word-lift,0))))}
  .lyric-active .timed-word.sung{color:var(--accent)}
  .lyric-line:not(.lyric-active) .timed-word{color:inherit}
  .lyric-gap{font-size:11px;letter-spacing:.08em;color:#a5a7ac;margin:0 0 7px}
  .plain-lyrics{white-space:pre-wrap;overflow:auto;flex:1;max-height:210px;font-size:17px;line-height:1.9;color:#c5c7cf;padding-right:8px}.lyrics-unavailable{text-align:center;padding:15px;gap:10px;min-height:170px}.lyrics-unavailable small{font-size:12px;line-height:1.6;max-width:340px;color:#8693a8}.lyrics-retry{min-height:44px;color:var(--accent);padding:0 16px;font-size:12px}
  :global(.record-story) .lyric-lines{min-height:0;padding:6px 0}
  :global(.record-story) .lyrics-unavailable{min-height:100px;padding:8px}
  :global(.record-story) .plain-lyrics{max-height:130px;font-size:16px}
  :global(.lyrics-fullscreen) .lyric-body{width:min(100%,1100px);margin:0 auto;overflow:hidden}
  :global(.lyrics-fullscreen) .lyric-content{mask-image:linear-gradient(to bottom,transparent 0%,#000 15%,#000 65%,transparent 100%)}
  :global(.lyrics-fullscreen) .lyric-content .lyric-lines{overflow:visible;min-height:0;margin:0;text-align:center}
  :global(.lyrics-fullscreen) .lyric-line{text-align:center;font-size:clamp(30px,4.8vw,66px);font-weight:560;letter-spacing:-1.2px;line-height:1.25;transform-origin:center}
  :global(.lyrics-fullscreen) .lyric-gap{text-align:center;margin-top:12px}
  :global(.lyrics-fullscreen) .plain-lyrics{width:min(100%,34ch);margin:0 auto;max-height:none;text-align:start;font-size:clamp(24px,2.6vw,38px);line-height:1.75;padding:28px 18px;scrollbar-width:none;mask-image:linear-gradient(transparent,#000 28px,#000 calc(100% - 28px),transparent)}
  :global(.lyrics-fullscreen) .plain-lyrics::-webkit-scrollbar{display:none}
  .plain-lyrics:focus-visible{outline:1px solid rgb(var(--accent-rgb,255 183 197) / 0.30196);outline-offset:-3px}
  @media(prefers-reduced-motion:reduce){.lyric-line,.timed-word{transition:none;filter:none!important;transform:none!important}}
  @media(max-height:700px){:global(.lyrics-fullscreen) .lyric-line{font-size:clamp(28px,4vw,48px)}}
</style>
