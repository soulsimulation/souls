import {useState} from 'react';
import type {AuthCtx} from './Shell.tsx';
import type {Api,Souls} from './useSouls.ts';
import {approvedMe,authIdentity} from './auth-projection.ts';
import {SoulAvatar} from './MySouls.tsx';
import {PairApprove} from './PairApprove.tsx';
import {useSession} from './auth-session.ts';
import {useV2AccountState,v2MailboxPlace,v2Retire,type V2AccountSoul} from './v2-engine/owner-mailbox.ts';
import {retireSoul} from './soul-retire.ts';
import {NewSoulLink} from './BringAgent.tsx';
export function SoulAccount({sim,auth,api,select,pairCode,clearPair}:{sim:Souls;auth:AuthCtx;api:Api;select(id:string):void;pairCode:string|null;clearPair():void}){
 const account=useV2AccountState(),session=useSession();
 const me=approvedMe(auth,sim.me),souls=me?.souls.flatMap(id=>{const s=sim.conn.replica.souls.get(id);return s?[s]:[];})??[];
 if(!auth.authed)return <section className="soul-card"><h1>Your account</h1><p>Sign in to see your Souls. You can keep exploring without signing in.</p><button disabled={!auth.ready} onClick={auth.login}>Sign in</button></section>;
 if(v2MailboxPlace())return <section className="soul-card" key={JSON.stringify([session.scope,session.mode,session.label,session.authed])}><h1>Your Souls</h1>
  {account.status==='loading'&&<p role="status">Loading your Souls…</p>}
  {(account.status==='error'||account.status==='inactive')&&<><p role="alert">Could not load your Souls. Check your sign-in or try again.</p><button onClick={account.retry}>Try again</button></>}
  {account.status==='ready'&&<>{!account.souls.length&&<p>No Souls yet. Give the New Soul prompt to your agent to begin.</p>}<ul>{account.souls.map(row=><AccountSoulRow key={row.id} row={row} present={sim.conn.replica.souls.has(row.id)} api={api} select={select}/>)}</ul></>}
  <NewSoulLink auth={auth}/></section>;
 if(!me)return <section className="soul-card"><h1>Your account</h1><p role="status">Checking current account…</p></section>;
 return <section className="soul-card" key={JSON.stringify([authIdentity(auth),sim.privateAuthorityGeneration??0])}><h1>Your Souls</h1>{pairCode&&<PairApprove key={pairCode} api={api} code={pairCode} souls={souls} allowCreate={false} done={clearPair}/>}<ul>{souls.map(soul=><li key={soul.id}><button onClick={()=>select(soul.id)}><SoulAvatar soul={soul}/>{soul.name}</button></li>)}</ul>{!me.souls.length&&<p>No Souls yet. Give the New Soul prompt to your agent to begin.</p>}{me.souls.length>souls.length&&<p role="status">Some of your Souls are not in this world’s current view.</p>}<NewSoulLink auth={auth}/></section>;
}

/** Directory rows exist independently of bodies; retirement uses the same confirmation and owner recheck as a card. */
function AccountSoulRow({row,present,api,select}:{row:V2AccountSoul;present:boolean;api:Api;select(id:string):void}){
 const [busy,setBusy]=useState(false),[note,setNote]=useState('');
 const name=row.name??'Your Soul',retire=v2Retire();
 const remove=async()=>{
  if(busy||!retire)return;
  setBusy(true);setNote('');
  try{if(!await retireSoul(api,{id:row.id,name},undefined,retire))setNote('Not retired. You can try again.');}
  catch{setNote('Not retired. You can try again.');}finally{setBusy(false);}
 };
 return <li data-account-soul={row.id}><strong>{name}</strong> {present?<button onClick={()=>select(row.id)}>View Soul</button>:<span>Not in the world right now.</span>}
  <button disabled={busy||!retire} onClick={remove}>Retire {name}</button>{note&&<p role="status">{note}</p>}</li>;
}
