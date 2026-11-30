import { neutralPalette, type Palette } from './palette';
/** One small, disposable WebGL surface. It only runs while its canvas is visible. */
export function createAura(canvas: HTMLCanvasElement, sample: ()=>{energy:number;playing:boolean;colors?:Palette}) {
  const gl=canvas.getContext('webgl',{alpha:true,antialias:false,premultipliedAlpha:false,powerPreference:'low-power'});
  if (!gl) {canvas.dataset.renderer='css';return ()=>{};}
  let program:WebGLProgram|null=null,buffer:WebGLBuffer|null=null,frame=0,visible=true,energy=0,last=0,disposed=false;
  const shaders:WebGLShader[]=[];
  let colors=neutralPalette.map(c=>[...c]);
  const motion=window.matchMedia('(prefers-reduced-motion: reduce)');
  let reduced=motion.matches||['reduced','off'].includes(document.documentElement.dataset.motion||''),enabled=true;
  const compile=(type:number,source:string)=>{const s=gl.createShader(type);if(!s)throw Error();shaders.push(s);gl.shaderSource(s,source);gl.compileShader(s);if(!gl.getShaderParameter(s,gl.COMPILE_STATUS))throw Error();return s;};
  const clear=()=>{if(buffer)gl.deleteBuffer(buffer);if(program)gl.deleteProgram(program);for(const s of shaders)gl.deleteShader(s);};
  try {
    program=gl.createProgram();if(!program)throw Error();
    gl.attachShader(program,compile(gl.VERTEX_SHADER,'attribute vec2 a_position;varying vec2 v_uv;void main(){v_uv=a_position*.5+.5;gl_Position=vec4(a_position,0.,1.);}'));
    gl.attachShader(program,compile(gl.FRAGMENT_SHADER,`precision mediump float;varying vec2 v_uv;uniform float u_time;uniform float u_bass;uniform vec2 u_resolution;uniform vec3 u_color_one;uniform vec3 u_color_two;
      void main(){vec2 p=v_uv-.5;float aspect=u_resolution.x/max(1.,u_resolution.y);p.x*=min(1.6,aspect);float drift=sin(u_time*.45)*u_bass*.035;
      float warm=exp(-length((p-vec2(-.19,drift))*vec2(3.7,3.1))*(3.2-u_bass*.5));float cool=exp(-length((p-vec2(.2,-drift))*vec2(3.6,3.))*(3.2-u_bass*.5));
      float mask=1.-smoothstep(.14,.54,length(v_uv-.5));float alpha=(warm+cool)*mask*(.19+u_bass*.28);vec3 color=mix(u_color_one,u_color_two,cool/max(.001,warm+cool));gl_FragColor=vec4(color,alpha);}`));
    gl.linkProgram(program);if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error();
    canvas.dataset.renderer='webgl';
    buffer=gl.createBuffer();if(!buffer)throw Error();gl.bindBuffer(gl.ARRAY_BUFFER,buffer);gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,1,-1,-1,1,-1,1,1,-1,1,1]),gl.STATIC_DRAW);
    const position=gl.getAttribLocation(program,'a_position');gl.useProgram(program);gl.enableVertexAttribArray(position);gl.vertexAttribPointer(position,2,gl.FLOAT,false,0,0);
    const time=gl.getUniformLocation(program,'u_time'),bass=gl.getUniformLocation(program,'u_bass'),resolution=gl.getUniformLocation(program,'u_resolution');
    const one=gl.getUniformLocation(program,'u_color_one'),two=gl.getUniformLocation(program,'u_color_two');
    const draw=(now:number)=>{
      frame=0;if(disposed || gl.isContextLost() || !visible || document.hidden)return;
      const value=sample(),target=reduced?0:value.playing?Math.max(0,Math.min(1,value.energy)):0;
      const dt=last?Math.min(100,now-last):16;last=now;energy+=(target-energy)*(1-Math.exp(-dt/(target>energy?65:220)));
      const palette=value.colors || neutralPalette;let colorMoving=false;
      colors=colors.map((c,i)=>c.map((v,b)=>{const delta=palette[i][b]-v;colorMoving ||= Math.abs(delta)>.003;return reduced?palette[i][b]:v+delta*(1-Math.exp(-dt/260));}));
      const width=Math.min(800,Math.round(canvas.clientWidth*Math.min(1.5,devicePixelRatio || 1))),height=Math.min(800,Math.round(canvas.clientHeight*Math.min(1.5,devicePixelRatio || 1)));
      if(canvas.width!==width || canvas.height!==height){canvas.width=width;canvas.height=height;}
      gl.viewport(0,0,canvas.width,canvas.height);gl.uniform1f(time,reduced?0:now/1000);gl.uniform1f(bass,energy);gl.uniform2f(resolution,canvas.width,canvas.height);gl.uniform3fv(one,colors[0]);gl.uniform3fv(two,colors[1]);gl.drawArrays(gl.TRIANGLES,0,6);
      if (!reduced && (value.playing || energy>.005 || colorMoving)) frame=requestAnimationFrame(draw);
    };
    const wake=()=>{if(enabled && !frame && !disposed && visible && !document.hidden)frame=requestAnimationFrame(draw);};
    const appearance=()=>{reduced=motion.matches||['reduced','off'].includes(document.documentElement.dataset.motion||'');enabled=Number(document.documentElement.style.getPropertyValue('--glow')||1)>0;if(!enabled){cancelAnimationFrame(frame);frame=0;}else wake();};
    const observer=new IntersectionObserver(entries=>{visible=entries.some(e=>e.isIntersecting);if(!visible){cancelAnimationFrame(frame);frame=0;}else wake();});observer.observe(canvas);
    const resize=new ResizeObserver(wake);resize.observe(canvas);
    const lost=(e:Event)=>{e.preventDefault();disposed=true;canvas.dataset.renderer='css';cancelAnimationFrame(frame);frame=0;};
    // A restored context uses the static CSS glow until the component is remounted.
    canvas.addEventListener('webglcontextlost',lost);document.addEventListener('visibilitychange',wake);motion.addEventListener('change',appearance);document.addEventListener('tracksy-appearance',appearance);
    // Pause stops animation; this low-rate check wakes it on the next playback transition.
    const timer=setInterval(wake,250);appearance();
    return ()=>{disposed=true;clearInterval(timer);cancelAnimationFrame(frame);observer.disconnect();resize.disconnect();canvas.removeEventListener('webglcontextlost',lost);document.removeEventListener('visibilitychange',wake);motion.removeEventListener('change',appearance);document.removeEventListener('tracksy-appearance',appearance);clear();};
  } catch { canvas.dataset.renderer='css';clear();return ()=>{}; }
}
