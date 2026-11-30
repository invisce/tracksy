/** Focus a newly expanded panel without trapping keyboard navigation. */
export function panelFocus(node: HTMLElement, active = true) {
  const previous = document.activeElement as HTMLElement | null;
  const focus = () => node.querySelector<HTMLElement>('button:not(:disabled),input:not(:disabled)')?.focus({preventScroll:true});
  const restore = () => { if (node.contains(document.activeElement)) previous?.focus({preventScroll:true}); };
  if(active)focus();
  return { update(open:boolean) {if(open&&!active)focus();else if(!open&&active)restore();active=open;}, destroy:restore };
}

