import { afterEach, beforeEach, vi } from 'vitest';
import { cleanup } from '@testing-library/svelte';

vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
vi.stubGlobal('matchMedia',(media:string)=>({media,matches:false,onchange:null,addEventListener:vi.fn(),removeEventListener:vi.fn(),addListener:vi.fn(),removeListener:vi.fn(),dispatchEvent:()=>true}));
vi.spyOn(HTMLCanvasElement.prototype,'getContext').mockReturnValue(null);
Object.defineProperty(Element.prototype,'getAnimations',{configurable:true,value:()=>[]});
beforeEach(() => localStorage.clear());
afterEach(() => cleanup());

// jsdom has no Web Animations API; finish transitions without claiming visual coverage.
Object.defineProperty(Element.prototype,'animate',{configurable:true,value:()=>{const a={onfinish:null as (()=>void)|null,cancel(){this.onfinish=null;},currentTime:0,playState:'finished',effect:null};queueMicrotask(()=>a.onfinish?.());return a;}});
