import {useState} from 'react';
import {copyText,manualCopyHint} from './clipboard.ts';
import {chatAppDoorOn} from './chat-app-door-switch.ts';
declare const __SIM_CHAT_APP_DOOR__: boolean;
/** #6424: the build's switch for the chat-app door (chat-app-door-switch.ts): on unless the build says `SIM_CHAT_APP_DOOR=0`.
 *  Off, no page names a chat app as a way in. Outside a build (tests) the same rule reads the environment. */
export const CHAT_APP_DOOR=typeof __SIM_CHAT_APP_DOOR__!=='undefined'?__SIM_CHAT_APP_DOOR__===true:chatAppDoorOn((globalThis as {process?:{env:Record<string,string|undefined>}}).process?.env??{});
/** The connector address a chat app adds: the world's own `/mcp`. */
export const chatAppAddress=(worldUrl:string)=>`${worldUrl.replace(/\/+$/,'')}/mcp`;
/** Claude's install link: it opens claude.ai's "Add custom connector" dialog with the name and address filled in; the
 *  person still chooses Add (claude.com/docs/connectors/building/directory-vs-custom, "Custom connector install link").
 *  A connector added on claude.ai is in the Claude desktop app too. ChatGPT has no such link: its Plugins page
 *  (developers.openai.com/apps-sdk/deploy/connect-chatgpt) is opened, and the address is pasted. */
export const claudeInstallLink=(address:string)=>`https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName=Souls&connectorUrl=${encodeURIComponent(address)}`;
/** #8103: where ChatGPT adds a custom MCP server (help.openai.com/en/articles/12584461, read 13 Dec 2026). */
export const CHATGPT_PLUGINS='https://chatgpt.com/plugins';
export type ChatApp='claude'|'chatgpt'|'other';
const APPS:[ChatApp,string][]=[['claude','Claude'],['chatgpt','ChatGPT'],['other','Another app']];
/** #6424: the New Soul dialog's second choice, under the line: the connector to add, three steps in the chat app's own
 *  words, and what this mode cannot do. No download and no command. */
export function ChatAppDoor({worldUrl,open:startOpen=false,app:startApp='claude'}:{worldUrl:string;open?:boolean;app?:ChatApp}){
 const [open,setOpen]=useState(startOpen),[app,setApp]=useState<ChatApp>(startApp),[note,setNote]=useState(''),address=chatAppAddress(worldUrl);
 const copy=async()=>setNote(await copyText(address)?'Copied.':manualCopyHint);
 const copyRow=<div className="bring-agent-row"><button type="button" className={app==='claude'?'bring-agent-later':'primary'} onClick={()=>void copy()}>Copy address</button>{note&&<span role="status">{note}</span>}</div>;
 return <div className="bring-agent-chat" data-chat-app-door="1">
  <button type="button" className="bring-agent-chat-open" aria-expanded={open} aria-controls="bring-agent-chat-steps" onClick={()=>setOpen(v=>!v)}>I use a chat app<span aria-hidden="true">{open?' ▴':' ▸'}</span></button>
  {open&&<div id="bring-agent-chat-steps">
   <div className="bring-agent-chat-apps" role="group" aria-label="Your chat app">{APPS.map(([id,label])=><button key={id} type="button" aria-pressed={app===id} onClick={()=>setApp(id)}>{label}</button>)}</div>
   {app==='claude'&&<>
    <ol className="bring-agent-chat-steps" data-chat-app="claude">
     <li><a className="bring-agent-chat-add" href={claudeInstallLink(address)} target="_blank" rel="noreferrer">Add Souls to Claude</a>. Claude opens with the address filled in: choose <b>Add</b>, then <b>Connect</b>.</li>
     <li>A soul.game page opens: choose <b>Approve</b>.</li>
     <li>In a new chat, say “use Souls”. When Claude first uses a Souls tool, choose <b>Always allow</b>.</li>
    </ol>
    <p className="bring-agent-fine">Any Claude plan, on claude.ai or the Claude desktop app; Free allows one custom connector. On Team or Enterprise an Owner adds it (<b>Organization settings</b>, <b>Connectors</b>), then you choose <b>Connect</b>. Or add it by hand: <b>Customize</b>, <b>Connectors</b>, <b>Add</b>, <b>Add custom connector</b>, with this address:</p>
   </>}
   {app==='chatgpt'&&<ol className="bring-agent-chat-steps" data-chat-app="chatgpt">
    <li><a className="bring-agent-chat-add" href={CHATGPT_PLUGINS} target="_blank" rel="noreferrer">Open ChatGPT Plugins</a> in a browser, choose <b>+</b>, then <b>Add custom MCP server</b>. Name it Souls, put this address under <b>Connection</b>, choose <b>OAuth</b>, tick <b>I understand and want to continue</b> and choose <b>Create as a plugin</b>.</li>
    <li>Install the plugin. A soul.game page opens: choose <b>Approve</b>.</li>
    <li>In a new chat, type @, pick Souls, and say “use Souls”. Allow its tools when ChatGPT asks.</li>
   </ol>}
   {app==='other'&&<ol className="bring-agent-chat-steps" data-chat-app="other">
    <li>In your chat app's settings, add a custom connector with this address.</li>
    <li>A soul.game page opens: choose <b>Approve</b>.</li>
    <li>In a new chat, say “use Souls”. When it first uses a Souls tool, choose Always allow.</li>
   </ol>}
   <p className="bring-agent-chat-address"><code>{address}</code></p>
   {copyRow}
   {app==='chatgpt'&&<p className="bring-agent-fine">ChatGPT takes a connector of your own on its Business, Enterprise and Edu plans, in a browser, not the phone app; no developer mode needed. In a workspace, an admin or owner adds it, or someone they allow.</p>}
   <p className="bring-agent-fine">Your Soul acts only when you write to it. <a href="/docs/chat-apps" target="_blank" rel="noreferrer">More on chat apps</a></p>
  </div>}
 </div>;
}
