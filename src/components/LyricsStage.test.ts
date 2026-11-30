import { render,screen,fireEvent } from '@testing-library/svelte';
import { expect,it,vi } from 'vitest';
import LyricsStage from './LyricsStage.svelte';
import { recordLyrics } from '../lib/lyrics';
it('seeks by line and keeps remote text escaped while highlighting the active word',async()=>{
  const onseek=vi.fn();const lyrics=recordLyrics({syncedLyrics:'[00:01.00]<00:01.00>Hello <00:02.00>world\n[00:04.00]<script>alert(1)</script>'},8000);
  const {container}=render(LyricsStage,{lyrics,position:1500,onseek,onretry:vi.fn()});
  expect(container.querySelector('.lyric-active')?.textContent).toBe('Hello world');
  expect(container.querySelector('.timed-word')?.getAttribute('style')).toContain('50%');expect(container.querySelector('script')).toBeNull();
  await fireEvent.click(screen.getByRole('button',{name:/Seek to lyric at 4 seconds/}));expect(onseek).toHaveBeenCalledWith(4000);
});
it('keeps plain lyrics readable without pretending they are synced',()=>{
  const {container}=render(LyricsStage,{lyrics:recordLyrics({plainLyrics:'These words have no timestamps'},8000),position:4000,onseek:vi.fn(),onretry:vi.fn()});
  expect(screen.getByText('These words have no timestamps')).not.toBeNull();expect(container.querySelector('.lyric-active')).toBeNull();expect(screen.queryByRole('button',{name:/Seek to lyric/})).toBeNull();
});
it('keeps the lyric viewport free of metadata labels',()=>{
  const lyrics={...recordLyrics({syncedLyrics:'[00:01.00]A long lyric line\n[00:05.00]Another line'},10000),source:'LRCLIB',cached:true};
  const {container}=render(LyricsStage,{lyrics,position:2000,fullscreen:true,onseek:vi.fn(),onretry:vi.fn()});
  expect(screen.queryByText(/LRCLIB · Saved offline/)).toBeNull();
  expect(container.querySelector('.lyric-content')?.contains(container.querySelector('.lyric-active'))).toBe(true);
});
it('keeps timed word nodes and line measurements stable when focus moves',async()=>{
  const lyrics=recordLyrics({syncedLyrics:'[00:01.00]<00:01.00>First <00:02.00>line\n[00:04.00]<00:04.00>Next <00:05.00>line\n[00:08.00]Third line\n[00:12.00]Fourth line\n[00:16.00]Fifth line\n[00:20.00]Sixth line'},24000);
  const props={lyrics,position:3000,onseek:vi.fn(),onretry:vi.fn()};
  const {container,rerender}=render(LyricsStage,props);
  const next=screen.getByRole('button',{name:/Seek to lyric at 4 seconds/});
  const word=next.querySelector('.timed-word');
  expect(container.querySelectorAll('.lyric-line')).toHaveLength(5);
  await rerender({...props,position:4500});
  expect(container.querySelector('.lyric-active')).toBe(next);
  expect(next.querySelector('.timed-word')).toBe(word);
  expect(next.style.getPropertyValue('--lyric-y')).toBe('0px');
  expect(next.style.getPropertyValue('--lyric-scale')).toBe('1');
});
