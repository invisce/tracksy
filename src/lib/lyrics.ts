import { parseDocument } from 'yaml';

export interface Word { text: string; start: number; end: number }
export interface LyricLine { text: string; start: number; end: number; words: Word[] }
export interface Lyrics { status: 'loading'|'synced'|'plain'|'instrumental'|'missing'|'error'; lines: LyricLine[]; plain?: string; source?: string; cached?: boolean; message?: string }
export interface LyricsRecord { instrumental?: boolean; syncedLyrics?: string|null; plainLyrics?: string|null; lyricsfile?: string|null }
const LIMIT = 500_000;
const finiteTime = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n) && n >= 0 && n <= 86_400_000;
function time(text: string) {
  const m = /^(\d{1,3}):([0-5]\d)(?:[.:](\d{1,3}))?$/.exec(text);
  return m ? Number(m[1])*60000+Number(m[2])*1000+Number((m[3] || '').padEnd(3,'0')) : NaN;
}
function finish(lines: LyricLine[], duration: number): LyricLine[] {
  lines.sort((a,b)=>a.start-b.start);
  return lines.filter((line,i)=>!i || line.start !== lines[i-1].start).map((line,i,all)=> {
    const end = Math.max(line.start, Math.min(line.end || duration,all[i+1]?.start ?? duration));
    let words = line.words.filter((w,i,a)=>finiteTime(w.start) && w.start >= line.start && w.start < end && (!i || w.start >= a[i-1].start)).map((w,i,a)=>({...w,end:Math.max(w.start,Math.min(w.end || a[i+1]?.start || end,a[i+1]?.start ?? end,end))}));
    if (words.map(w=>w.text).join('').replace(/\s/g,'') !== line.text.replace(/\s/g,'')) words=[];
    else if (words.length && words.map(w=>w.text).join('') !== line.text) {
      let cursor=0;
      words=words.map((word,i)=>{const at=line.text.indexOf(word.text.trim(),cursor),end=at+word.text.trim().length;const text=line.text.slice(cursor,i===words.length-1?line.text.length:end);cursor=end;return {...word,text};});
    }
    return {...line,end,words};
  });
}
export function parseLrc(input: string, duration: number): LyricLine[] {
  if (input.length > LIMIT) return [];
  const offset = Number(/\[offset:([+-]?\d+)\]/i.exec(input)?.[1] || 0);
  const lines: LyricLine[] = [];
  for (const raw of input.replace(/^\uFEFF/,'').split(/\r?\n/).slice(0,10000)) {
    const tags = [...raw.matchAll(/\[([^\]]+)\]/g)].filter(m=>Number.isFinite(time(m[1])));
    if (!tags.length) continue;
    const content = raw.slice(tags.at(-1)!.index!+tags.at(-1)![0].length).trim();
    const marks = [...content.matchAll(/<([^>]+)>/g)];
    const text = content.replace(/<\d{1,3}:[^>]+>/g,'');
    for (const tag of tags) {
      const shift = time(tag[1])-time(tags[0][1])-offset;
      const words = marks.map((m,i)=>({text:content.slice(m.index!+m[0].length,marks[i+1]?.index ?? content.length),start:Math.max(0,time(m[1])+shift),end:0}));
      const start = Math.max(0,time(tag[1])-offset);
      if (finiteTime(start)) lines.push({start,end:duration,text,words});
    }
  }
  return finish(lines,duration);
}
function parseLyricsfile(input: string, duration: number): LyricLine[] {
  if (input.length > LIMIT) return [];
  try {
    const doc = parseDocument(input,{schema:'core',uniqueKeys:true});
    if (doc.errors.length) return [];
    const data = doc.toJS({maxAliasCount:0});
    if (!Array.isArray(data?.lines) || data.lines.length > 10000) return [];
    const lines: LyricLine[] = data.lines.filter((l: Record<string,unknown>)=>l && typeof l.text === 'string' && finiteTime(l.start_ms)).map((l: {text:string;start_ms:number;end_ms:number;words?:{text:string;start_ms:number;end_ms?:number}[]})=>({text:l.text,start:l.start_ms,end:finiteTime(l.end_ms)?l.end_ms:duration,words:Array.isArray(l.words)?l.words.filter(w=>typeof w?.text === 'string' && finiteTime(w.start_ms) && (w.end_ms === undefined || (finiteTime(w.end_ms) && w.end_ms >= w.start_ms))).map(w=>({text:w.text,start:w.start_ms,end:finiteTime(w.end_ms)?w.end_ms:0})):[]}));
    return finish(lines,duration);
  } catch { return []; }
}
export function recordLyrics(record: LyricsRecord, duration: number): Lyrics {
  if (record.instrumental === true) return {status:'instrumental',lines:[]};
  const file = typeof record.lyricsfile === 'string' ? parseLyricsfile(record.lyricsfile,duration) : [];
  const lrc = typeof record.syncedLyrics === 'string' ? parseLrc(record.syncedLyrics,duration) : [];
  const lines = file.some(l=>l.words.length) || !lrc.length ? file : lrc;
  if (lines.some(l=>l.text.trim())) return {status:'synced',lines};
  if (typeof record.plainLyrics === 'string' && record.plainLyrics.trim() && record.plainLyrics.length <= LIMIT) return {status:'plain',lines:[],plain:record.plainLyrics};
  return {status:'missing',lines:[]};
}
export function activeLine(lines: LyricLine[], position: number) {
  let lo = 0, hi = lines.length-1, active = -1;
  while (lo <= hi) { const mid = (lo+hi) >>> 1; if (lines[mid].start <= position) { active=mid;lo=mid+1; } else hi=mid-1; }
  return active;
}
export const wordProgress = (word: Word, position: number) => Math.max(0,Math.min(1,(position-word.start)/Math.max(1,word.end-word.start)));

const lineWordsCache = new WeakMap<LyricLine, Word[]>();

export function lineWords(line: LyricLine): Word[] {
  if (line.words.length) return line.words;
  const cached = lineWordsCache.get(line);
  if (cached) return cached;
  if (!line.text.trim() || line.end <= line.start) {
    const empty: Word[] = [];
    lineWordsCache.set(line, empty);
    return empty;
  }
  const tokens = line.text.match(/\S+\s*/g) || [];
  if (!tokens.length) {
    const empty: Word[] = [];
    lineWordsCache.set(line, empty);
    return empty;
  }
  const span = Math.min(line.end - line.start, Math.max(1600, tokens.length * 520));
  const weights = tokens.map(t => Math.max(1, t.trim().length));
  const total = weights.reduce((a, b) => a + b, 0);
  let cursor = line.start;
  const words = tokens.map((text, i) => {
    const dur = (span * weights[i]) / total;
    const start = cursor;
    const end = i === tokens.length - 1 ? line.start + span : cursor + dur;
    cursor = end;
    return { text, start, end };
  });
  lineWordsCache.set(line, words);
  return words;
}

// Original, fictional words with explicit preview timing; never used for native tracks.
export const previewLyrics: Lyrics = {...recordLyrics({syncedLyrics:'[00:00.00] A little room for the music\n[00:20.00] Let the quiet carry us\n[01:20.00] Somewhere the daylight lingers\n[01:24.00]<01:24.00>We <01:24.50>leave <01:25.00>the <01:25.50>windows <01:27.00>open\n[01:28.00]And let the evening find us\n[01:32.00]A place between the tides\n[01:45.00]\n[02:00.00]We follow the light home\n[02:06.00]And leave a little room\n[02:12.00]For the music to move\n[02:20.00]'},360000),source:'Design preview'};
