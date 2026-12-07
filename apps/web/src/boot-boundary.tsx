import { Component, type ReactNode } from 'react';
import { report, scriptName } from './client-errors.ts';

/** #5604: index.html's boot watch (its head script `boot-watch`). */
function bootWatch(){return (globalThis as unknown as {__soulsBoot?:{started():void;fail(e:unknown):void}}).__soulsBoot;}
/** #5604: an error that reaches the root (a lazy part the app draws, such as the homepage's launcher, that does not
 *  load) shows the boot watch's message and its Try again, not a blank page. React has logged it to the console; a caught
 *  error no longer reaches the window's error event, so it is reported here as client-errors.ts reports one. An optional
 *  part (optional-part.tsx) has its own boundary and never reaches this one (#6356). */
export class BootBoundary extends Component<{children:ReactNode},{failed:boolean}>{
 override state={failed:false};
 static getDerivedStateFromError(){return {failed:true};}
 override componentDidCatch(e:unknown){report('js',e instanceof Error?e.message:typeof e,e instanceof Error?scriptName(String(e.stack??'').split('\n').slice(1).join(' ')):'');bootWatch()?.fail(e);}
 override render(){return this.state.failed?null:this.props.children;}
}
/** #5604: the page's code ran to its end; index.html's boot watch no longer reads a load as failed. */
export function bootStarted(){bootWatch()?.started();}
