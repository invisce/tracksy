import { expect,it } from 'vitest';
import { activeLine,lineWords,parseLrc,recordLyrics,wordProgress } from './lyrics';
it('parses enhanced and repeated LRC timestamps with offsets without inventing word timing',()=>{
  const lines=parseLrc('[offset:+150]\n[00:02.00][00:12.00]<00:02.00>Hello <00:03.00>there\n[00:15.00]A whole line\n[00:18.00]\n[00:19.00]The end',20000);
  expect(lines.map(l=>l.start)).toEqual([1850,11850,14850,17850,18850]);
  expect(lines[0].words.map(w=>w.start)).toEqual([1850,2850]);expect(lines[1].words[0].start).toBe(11850);
  expect(lines[2].words).toEqual([]);expect(lines[3].text).toBe('');
  expect(activeLine(lines,100)).toBe(-1);expect(activeLine(lines,11850)).toBe(1);expect(activeLine(lines,0)).toBe(-1);
  expect(wordProgress(lines[0].words[0],2350)).toBe(.5);expect(wordProgress(lines[0].words[0],99999)).toBe(1);
});
it('supports LRCLIB Lyricsfile words, restores spacing, and falls back when YAML is invalid',()=>{
  const data=recordLyrics({lyricsfile:"version: '1.0'\nlines:\n- text: Hello there\n  start_ms: 1000\n  end_ms: 4000\n  words:\n  - {text: Hello, start_ms: 1000, end_ms: 2000}\n  - {text: there, start_ms: 2200, end_ms: 3500}\n"},5000);
  expect(data.status).toBe('synced');expect(data.lines[0].words.map(w=>w.text).join('')).toBe('Hello there');
  expect(data.lines[0].words[1].start).toBe(2200);
  const noEnd=recordLyrics({lyricsfile:"version: '1.0'\nlines:\n- text: Word sync\n  start_ms: 1000\n  end_ms: 3000\n  words:\n  - {text: 'Word ', start_ms: 1000}\n  - {text: sync, start_ms: 1800}\n"},5000);
  expect(noEnd.lines[0].words).toEqual([{text:'Word ',start:1000,end:1800},{text:'sync',start:1800,end:3000}]);
  const fallback=recordLyrics({lyricsfile:'lines: [invalid',syncedLyrics:'[00:01.00]Safe fallback'},3000);
  expect(fallback.lines[0].text).toBe('Safe fallback');expect(fallback.lines[0].words).toEqual([]);
  expect(recordLyrics({lyricsfile:'x: &x [*x]\nlines: *x',plainLyrics:'Text only'},3000).status).toBe('plain');
});
it('handles unsynced text, instrumental records, invalid timestamps and bounded inputs',()=>{
  expect(recordLyrics({plainLyrics:'Just some words'},3000)).toMatchObject({status:'plain',plain:'Just some words',lines:[]});
  expect(recordLyrics({instrumental:true,syncedLyrics:'[00:01.00]Ignored'},3000).status).toBe('instrumental');
  expect(recordLyrics({},3000).status).toBe('missing');expect(parseLrc('broken\n[00:99.00]bad\n[00:01.00]Fine',3000)).toHaveLength(1);
  expect(parseLrc('x'.repeat(500001),3000)).toEqual([]);
  expect(parseLrc('[00:01.00]<00:NaN>bad timing',3000)[0].words).toEqual([]);
});
it('memoizes generated lineWords per LyricLine instance',()=>{
  const line={text:'One two three',start:1000,end:4000,words:[]};
  const first=lineWords(line);
  const second=lineWords(line);
  expect(first).toBe(second);
  expect(first).toHaveLength(3);
  const empty={text:'   ',start:1000,end:4000,words:[]};
  expect(lineWords(empty)).toBe(lineWords(empty));
});
