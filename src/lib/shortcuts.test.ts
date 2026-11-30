import {expect,it} from 'vitest';
import {shortcutAction,editsKeyboard} from './shortcuts';

it('matches explicit modifiers and ignores held keys, composition and handled events',()=>{
  expect(shortcutAction(new KeyboardEvent('keydown',{key:' '}))).toBe('toggle');
  expect(shortcutAction(new KeyboardEvent('keydown',{key:' ',shiftKey:true}))).toBe('stop');
  expect(shortcutAction(new KeyboardEvent('keydown',{key:'ArrowLeft',ctrlKey:true}))).toBe('previous');
  expect(shortcutAction(new KeyboardEvent('keydown',{key:'ArrowLeft',altKey:true}))).toBe('seek-back');
  expect(shortcutAction(new KeyboardEvent('keydown',{key:'k',metaKey:true}))).toBe('search');
  expect(shortcutAction(new KeyboardEvent('keydown',{key:'?',shiftKey:true}))).toBe('shortcuts');
  expect(shortcutAction(new KeyboardEvent('keydown',{key:'ArrowLeft'}))).toBeUndefined();
  expect(shortcutAction(new KeyboardEvent('keydown',{key:'k',ctrlKey:true,altKey:true}))).toBeUndefined();
  for(const flags of [{repeat:true},{isComposing:true}])expect(shortcutAction(new KeyboardEvent('keydown',{key:' ',...flags}))).toBeUndefined();
  const handled=new KeyboardEvent('keydown',{key:' ',cancelable:true});handled.preventDefault();expect(shortcutAction(handled)).toBeUndefined();
});
it('keeps native editing and slider controls outside playback shortcuts',()=>{
  for(const tag of ['input','textarea','select'])expect(editsKeyboard(document.createElement(tag))).toBe(true);
  const custom=document.createElement('div');custom.setAttribute('contenteditable','');const child=document.createElement('span');custom.append(child);expect(editsKeyboard(child)).toBe(true);
  custom.removeAttribute('contenteditable');custom.setAttribute('role','slider');expect(editsKeyboard(child)).toBe(true);
  expect(editsKeyboard(document.createElement('button'))).toBe(false);expect(editsKeyboard(window)).toBe(false);
});
