export class Fullscreen {
  private pending=Promise.resolve();
  private restore:boolean|undefined;
  constructor(private window:(enabled?:boolean)=>Promise<boolean>){}
  private run(action:()=>Promise<void>){const next=this.pending.catch(()=>{}).then(action);this.pending=next;return next;}
  stage(enabled:boolean){return this.run(async()=>{
    if(enabled && this.restore===undefined){const before=await this.window();if(!before)await this.window(true);this.restore=before;}
    else if(!enabled && this.restore!==undefined){if(await this.window()!==this.restore)await this.window(this.restore);this.restore=undefined;}
  });}
  toggle(){return this.run(async()=>{const target=!await this.window();await this.window(target);if(this.restore!==undefined)this.restore=target;});}
  exit(){return this.run(async()=>{if(await this.window())await this.window(false);if(this.restore!==undefined)this.restore=false;});}
}
