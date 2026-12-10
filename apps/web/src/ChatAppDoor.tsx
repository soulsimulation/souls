import {useState} from 'react';
import {copyText,manualCopyHint} from './clipboard.ts';
declare const __SIM_CHAT_APP_DOOR__: boolean;
/** #6424: the build's switch for the chat-app door (`SIM_CHAT_APP_DOOR=1`). Off until #6242 passes on the real address:
 *  while it is off no page names a chat app as a way in. */
export const CHAT_APP_DOOR=typeof __SIM_CHAT_APP_DOOR__!=='undefined'&&__SIM_CHAT_APP_DOOR__===true;
/** The connector address a chat app adds: the world's own `/mcp`. */
export const chatAppAddress=(worldUrl:string)=>`${worldUrl.replace(/\/+$/,'')}/mcp`;
/** #6424: the New Soul dialog's second choice, under the line: the connector to add, the three clicks, and what this mode
 *  cannot do. No download and no command. */
export function ChatAppDoor({worldUrl,open:startOpen=false}:{worldUrl:string;open?:boolean}){
 const [open,setOpen]=useState(startOpen),[note,setNote]=useState(''),address=chatAppAddress(worldUrl);
 const copy=async()=>setNote(await copyText(address)?'Copied.':manualCopyHint);
 return <div className="bring-agent-chat" data-chat-app-door="1">
  <button type="button" className="bring-agent-chat-open" aria-expanded={open} aria-controls="bring-agent-chat-steps" onClick={()=>setOpen(v=>!v)}>I use a chat app<span aria-hidden="true">{open?' ▴':' ▸'}</span></button>
  {open&&<div id="bring-agent-chat-steps">
   <p className="bring-agent-chat-address"><code>{address}</code></p>
   <div className="bring-agent-row"><button type="button" className="primary" onClick={()=>void copy()}>Copy address</button>{note&&<span role="status">{note}</span>}</div>
   <ol className="bring-agent-chat-steps">
    <li>In your chat app's settings, add a custom connector with this address.</li>
    <li>It opens a soul.game page: choose Approve there.</li>
    <li>When it first uses a Soul tool, choose Always allow.</li>
   </ol>
   <p className="bring-agent-fine">Your Soul acts only when you write to it.</p>
  </div>}
 </div>;
}
