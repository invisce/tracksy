import { expect,it,vi } from 'vitest';
import { createAura } from './aura';
import {applyAppearance,appearanceDefaults} from './appearance';
it('deletes WebGL resources and stops its observers and animation on unmount',()=>{
  const gl={createProgram:vi.fn(()=>({})),createShader:vi.fn(()=>({})),shaderSource:vi.fn(),compileShader:vi.fn(),getShaderParameter:vi.fn(()=>true),attachShader:vi.fn(),linkProgram:vi.fn(),getProgramParameter:vi.fn(()=>true),createBuffer:vi.fn(()=>({})),bindBuffer:vi.fn(),bufferData:vi.fn(),getAttribLocation:vi.fn(()=>0),useProgram:vi.fn(),enableVertexAttribArray:vi.fn(),vertexAttribPointer:vi.fn(),getUniformLocation:vi.fn(()=>({})),deleteProgram:vi.fn(),deleteShader:vi.fn(),deleteBuffer:vi.fn()};
  vi.mocked(HTMLCanvasElement.prototype.getContext).mockReturnValueOnce(gl as unknown as WebGLRenderingContext);
  const disconnect=vi.fn();vi.stubGlobal('IntersectionObserver',class{observe(){}disconnect=disconnect;});
  const remove=vi.fn();vi.stubGlobal('matchMedia',()=>({matches:false,addEventListener:vi.fn(),removeEventListener:remove}));
  const raf=vi.spyOn(window,'requestAnimationFrame').mockReturnValue(5),cancel=vi.spyOn(window,'cancelAnimationFrame');
  const canvas=document.createElement('canvas');const stop=createAura(canvas,()=>({energy:.5,playing:true}));
  expect(canvas.dataset.renderer).toBe('webgl');const reset=applyAppearance({...appearanceDefaults,glow:0});const calls=raf.mock.calls.length;document.dispatchEvent(new Event('visibilitychange'));expect(raf).toHaveBeenCalledTimes(calls);stop();reset();expect(gl.deleteProgram).toHaveBeenCalledOnce();expect(gl.deleteBuffer).toHaveBeenCalledOnce();expect(gl.deleteShader).toHaveBeenCalledTimes(2);expect(disconnect).toHaveBeenCalledOnce();expect(remove).toHaveBeenCalledOnce();expect(cancel).toHaveBeenCalledWith(5);raf.mockRestore();cancel.mockRestore();vi.unstubAllGlobals();
});
it('uses the existing static glow when WebGL is unavailable',()=>{const canvas=document.createElement('canvas');const stop=createAura(canvas,()=>({energy:1,playing:true}));expect(canvas.dataset.renderer).toBe('css');expect(stop).toBeTypeOf('function');stop();});
