export const shortcuts = [
  {action:'toggle',keys:'Space / K',label:'Play / pause',combos:['space','k']},
  {action:'stop',keys:'Shift + Space',label:'Stop and reset',combos:['shift+space']},
  {action:'previous',keys:'Ctrl + ←',label:'Previous track',combos:['ctrl+arrowleft']},
  {action:'next',keys:'Ctrl + →',label:'Next track',combos:['ctrl+arrowright']},
  {action:'seek-back',keys:'Alt + ←',label:'Back 5 seconds',combos:['alt+arrowleft']},
  {action:'seek-forward',keys:'Alt + →',label:'Forward 5 seconds',combos:['alt+arrowright']},
  {action:'volume-up',keys:'Ctrl + ↑',label:'Volume up 5%',combos:['ctrl+arrowup']},
  {action:'volume-down',keys:'Ctrl + ↓',label:'Volume down 5%',combos:['ctrl+arrowdown']},
  {action:'bookmark',keys:'B',label:'Add bookmark',combos:['b']},
  {action:'search',keys:'Ctrl + K',label:'Search',combos:['ctrl+k']},
  {action:'sidebar',keys:'Ctrl + B',label:'Expand / collapse sidebar',combos:['ctrl+b']},
  {action:'collection',keys:'F1',label:'Collection layout',combos:['f1']},
  {action:'studio',keys:'F2',label:'Library and now playing',combos:['f2']},
  {action:'theater',keys:'F3',label:'Fullscreen song',combos:['f3']},
  {action:'lyrics',keys:'F4',label:'Fullscreen lyrics',combos:['f4']},
  {action:'fullscreen',keys:'F11',label:'Toggle window fullscreen',combos:['f11']},
  {action:'shortcuts',keys:'?',label:'Keyboard shortcuts',combos:['?']},
] as const;

export function shortcutAction(e:KeyboardEvent){
  if(e.defaultPrevented || e.isComposing || e.repeat)return;
  const key=e.code==='Space'||e.key===' '?'space':e.key.toLowerCase();
  const combo=(e.ctrlKey||e.metaKey?'ctrl+':'')+(e.altKey?'alt+':'')+(e.shiftKey&&key!=='?'?'shift+':'')+key;
  return shortcuts.find(s=>(s.combos as readonly string[]).includes(combo))?.action;
}

export function editsKeyboard(target:EventTarget|null){
  return target instanceof HTMLElement && (target.isContentEditable || !!target.closest('input,textarea,select,[contenteditable]:not([contenteditable="false"]),[role="textbox"],[role="slider"],[role="spinbutton"],[role="combobox"]'));
}
