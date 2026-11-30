import { fetchLyricsRecord } from '../src/lib/lyrics-client';
import { recordLyrics } from '../src/lib/lyrics';
import { demoTracks } from '../src/lib/demo';
const button=document.querySelector<HTMLButtonElement>('#run')!,output=document.querySelector('#result')!;
button.onclick=async()=>{
  button.disabled=true;output.textContent='Checking…';
  try {
    const track={...demoTracks()[0],title:'I Want to Live',artist:'Borislav Slavov',album:"Baldur's Gate 3 (Original Game Soundtrack)",duration_ms:233000};
    const started=performance.now(),record=await fetchLyricsRecord(track,new AbortController().signal);
    if (!record) throw Error('No record returned');
    const lyrics=recordLyrics(record,track.duration_ms);
    output.textContent=JSON.stringify({status:lyrics.status,lines:lyrics.lines.length,wordTimedLines:lyrics.lines.filter(l=>l.words.length).length,requestAndParseMs:Math.round(performance.now()-started),boundary:'Actual frontend fetch and parser. Does not prove native audio synchronization.'},null,2);
  } catch(error) {output.textContent='Failed: '+String(error);}finally{button.disabled=false;}
};
