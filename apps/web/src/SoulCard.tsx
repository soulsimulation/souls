import {SoulAvatar} from './MySouls.tsx';
import {useEffect,useRef,useState} from 'react';
import type {PublicSoul} from '@souls/protocol';
import type {Api} from './useSouls.ts';
import {PUBLIC_SOUL_PATH,readPublicRecord,storyLine,type PublicRecord,type TimelineEntry} from './public-soul-record.ts';
import {publicSoulLink} from './soul-link.ts';
import {apiPath,worldKey,worldPath} from './world-path.ts';
import {BASE} from './base-path.ts';
import './SoulCard.css';
import {SoulMessageBox,soulStartPrompt,useSoulInbox,type AgentInbox} from './AgentMessageBox.tsx';
import {useV2AccountSouls,v2Act,v2PageWorldName,v2World} from './v2-engine/owner-mailbox.ts';
import {worldTitle} from './world-title.ts';
import {VisitorFrom} from './SoulTravel.tsx';
import {clockAt,clockTitle,useAgentPresence,type AgentHere} from './agent-presence.ts';
import {ApprovalCard} from './god-ui/ApprovalDialog.tsx';
import {retireQuestion,retireSoul} from './soul-retire.ts';
import {doingText} from './place-names.ts';
import {v2Stream} from './v2-engine/use-v2-souls.ts';
import {WAITING_PROMPT_MS,ageText,bodyPhrase,bodyWord,holderLine,newest,ownerLink,placeOf,readBody,readNow,reconnectSentence,readSlowed,slowedText,visitorPhrase,whyAway,type Body,type Link,type Now} from './soul-state.ts';

/** LINK (spec SOUL-LINK r3 §4, canvas v5): one Soul card, one frame, the status line changes shape.
 * Owner: Connected (link details inline, the agent's `now`, message box + receipt, Follow) · Disconnected (the body as a
 * zombie or asleep, the last `now` dimmed, the Reconnect box as the primary element; just approved: waiting for the agent)
 * · Pairing (the card is the approval). Visitor: Awake / Zombie / Asleep, place, `now`, Follow.
 * Never two of {message box, Reconnect box, Approve} at once. All server text is untrusted and rendered as text only. */
type Rec=PublicRecord|'loading'|'unavailable';
/** B3-3: on a world the new engine runs, the card says what the Soul is doing now (the stream's, souls.ts `status`).
 *  Read when this module loads: the page's main takes the inline config, and deletes it, when it mounts. */
const V2=typeof window!=='undefined'&&!!v2Stream();
/** What it is doing now; `activity`, the one its body is drawn with, names a pose the doing only gives the posture of. */
const doingNow=(soul:PublicSoul,activity?:string|null)=>V2&&soul.doing?doingText(soul.doing,activity,soul.id)||null:null;
/** `held`: the viewer pulled out of following this Soul; the button says "Follow again", as the chip's hint does. */
type Camera={following:boolean;held?:boolean;follow():void;stop():void};

/** The old process's per-Soul record. A world the new engine runs has none (the launcher answers it 404
 *  world.new-engine): the card is the stream's Soul (name, look, what it is doing), and nothing is asked. */
function usePublicRecord(api:Api,soulId:string):Rec{
 const [rec,setRec]=useState<Rec>(V2?'unavailable':'loading');
 useEffect(()=>{if(V2)return;let live=true,timer:ReturnType<typeof setTimeout>|undefined;setRec('loading');
  const read=async()=>{try{const r=await api(PUBLIC_SOUL_PATH(soulId));if(!live)return;
   if(r.status===404||r.status===405){setRec('unavailable');return;}
   const p=r.status===200?readPublicRecord(r.data):null;setRec(prev=>p??(prev!=='loading'?prev:'unavailable'));}catch{/* keep the last record */}
   if(live)timer=setTimeout(()=>void read(),10_000);};
  void read();return()=>{live=false;clearTimeout(timer);};},[api,soulId]);
 return rec;
}
/** The fade colour of an older server, as a body (green = present and awake); nothing new reads `fade` otherwise. */
const fadeBody=(rec:PublicRecord|null):Body|null=>rec?.fade&&['green','yellow','red'].includes(rec.fade.colour)?{state:'awake',doing:null,since:0}:null;

export type SoulCardProps={api:Api;soul:PublicSoul;owner:boolean;signedIn?:boolean;bodyEvent?:Body|null;camera?:Camera;activity?:string|null;
 /** owner only (#6518): things to ask under an empty message box (soul-asks.ts) */
 asks?:readonly string[]};
export function SoulCard(props:SoulCardProps){
 const rec=usePublicRecord(props.api,props.soul.id),r=rec==='loading'||rec==='unavailable'?null:rec;
 // COMMON-LINK §2 addendum: the replica's `now` is optional (present only when set); the record always carries it (or null)
 const x=props.soul as PublicSoul&{body?:unknown;now?:unknown};
 const body=newest(readBody(x.body),r?.body??null,props.bodyEvent??null)??fadeBody(r);
 const now=newest(readNow(x.now),r?.now??null);
 const place=placeOf(r?.self?.placePath);
 return props.owner?<OwnerCard {...props} body={body} now={now} place={place}/>:<SoulCardView soul={props.soul} view="visitor" body={body} now={now} place={place} camera={props.camera} story={r?.timeline} doing={doingNow(props.soul,props.activity)}/>;
}
function OwnerCard({api,soul,camera,signedIn=true,body,now,place,activity,asks}:SoulCardProps&{body:Body|null;now:Now|null;place:string|null}){
 const {inbox,send}=useSoulInbox(api,soul.id),here=useAgentPresence(soul.id);
 const link=ownerLink(here?.link??null,here);
 // 0.137: on a world the new engine runs, the directory retires it, and its agent's ask (`souls retire`) opens the question here
 const retireAsked=useV2AccountSouls().some(s=>s.id===soul.id&&s.retireAsked);
 // and disconnects it (the old route answers 409 `world.new-engine` there); Keep clears its agent's ask
 const disconnect=async()=>{const v2=v2Act('revoke');if(v2)return v2(soul.id);const r=await api(`/v1/souls/${encodeURIComponent(soul.id)}/revoke`,{});return r.status===200&&r.data?.ok===true;};
 const keep=async()=>{const v2=v2Act('keep');return v2?v2(soul.id):true;};
 return <SoulCardView soul={soul} view="owner" link={link} here={here} inbox={inbox} send={send} body={body} now={newest(now,readNow(inbox?.now))} place={place} mailbox={!!v2World()} unavailable={inbox?.unavailable===true} doing={doingNow(soul,activity)}
  prompt={soulStartPrompt(location.origin+apiPath(''),soul.name,worldTitle(v2PageWorldName(),worldKey),soul.id)} camera={camera} signedIn={signedIn} disconnect={disconnect} retire={()=>retireSoul(api,soul,()=>true,v2Act('retire'))} retireAsked={retireAsked} keep={keep} asks={asks}/>;
}

export type SoulCardViewProps={soul:PublicSoul;view:'owner'|'visitor';body:Body|null;now:Now|null;place:string|null;camera?:Camera;
 /** visitor only: the public biography, newest first (CTX-8) */
 story?:TimelineEntry[];
 /** owner only: the one state (null = not known yet), presence, inbox, the start prompt, Disconnect */
 link?:Link|null;here?:AgentHere|null;inbox?:AgentInbox|null;send?(text:string):Promise<unknown>;prompt?:string;signedIn?:boolean;disconnect?():Promise<boolean>;
 /** owner only (#3375): asks once, then retires the Soul for good */
 retire?():Promise<boolean>;
 /** owner only: its agent asked to retire it; the card asks the owner at once */
 retireAsked?:boolean;
 /** owner only: Keep on that ask clears it, so the agent hears the owner kept it */
 keep?():Promise<boolean>;
 /** fixtures and shots: a fixed clock, the link details (and Pair another session) open from the start */
 clock?:number;open?:{details?:boolean;pair?:boolean};
 /** owner only (B3-2): a v2 world's mailbox, which keeps a message until the agent takes it: the box shows without a link */
 mailbox?:boolean;
 /** owner only (#1330): the world or the page's connection to it is down. The status line says so instead of the last
  *  known link and activity, nothing blames the agent, and the box stays with its draft, unable to send. */
 unavailable?:boolean;
 /** B3-3: what it is doing now ("Walking"), shown in the status line while it is awake; null when not known */
 doing?:string|null;
 /** owner only, fixtures and shots: when the card began waiting for its agent's state (else when it first rendered without one) */
 checkingSince?:number;
 /** owner only (#6518): things to ask, under the message box while it is empty and can send */
 asks?:readonly string[]};
export function SoulCardView({soul,view,body,now,place,camera,story,link=null,here=null,inbox=null,send,prompt='',signedIn=true,disconnect,retire,retireAsked=false,keep,clock,open,mailbox=false,unavailable=false,doing=null,checkingSince,asks}:SoulCardViewProps){
 const t=clock??Date.now();
 const [copied,setCopied]=useState<''|'ok'|'failed'>('');
 const [details,setDetails]=useState(!!open?.details);
 const title=useRef<HTMLHeadingElement>(null),alive=useRef(true);
 useEffect(()=>{alive.current=true;return()=>{alive.current=false;};},[]);
 useEffect(()=>{setCopied('');},[soul.id]);
 useEffect(()=>{if(title.current?.offsetParent)title.current.focus({preventScroll:true});},[soul.id]);
 useEffect(()=>{if(!copied)return;const k=setTimeout(()=>setCopied(''),2200);return()=>clearTimeout(k);},[copied]);
 // the waiting variant offers the prompt after a minute: re-render once then
 const [,tick]=useState(0);
 const waitingSince=view==='owner'&&link?.reason==='approved-waiting'?link.since:null;
 // #456: while the world slows or refuses this Soul's own requests; the line goes at `until` with no event
 const slowed=readSlowed(soul.slowed),slowedNow=slowedText(slowed,t);
 useEffect(()=>{if(!slowed)return;const left=slowed.until-Date.now();if(left<=0)return;const k=setTimeout(()=>tick(n=>n+1),left+50);return()=>clearTimeout(k);},[slowed?.until,slowed?.reason]);
 useEffect(()=>{if(waitingSince==null)return;const left=waitingSince+WAITING_PROMPT_MS-Date.now();if(left<=0)return;const k=setTimeout(()=>tick(n=>n+1),left+50);return()=>clearTimeout(k);},[waitingSince]);
 // first day (27 Nov): an owner's card with no word of its agent says, after CHECKING_MS, what it is still waiting for
 const unknownSince=useRef<number|null>(null),unknown=view==='owner'&&!unavailable&&!link;
 if(!unknown)unknownSince.current=null;else unknownSince.current??=checkingSince??Date.now();
 const waited=unknown&&t-(checkingSince??unknownSince.current??t)>=CHECKING_MS;
 useEffect(()=>{if(!unknown||waited)return;const k=setTimeout(()=>tick(n=>n+1),(unknownSince.current??Date.now())+CHECKING_MS-Date.now()+50);return()=>clearTimeout(k);},[unknown,waited]);
 const share=async()=>{try{await navigator.clipboard.writeText(publicSoulLink(location.origin,worldPath,soul.id,BASE));if(alive.current)setCopied('ok');}catch{if(alive.current)setCopied('failed');}};

 // Pairing: the card is the approval (nothing else on it)
 if(view==='owner'&&link?.state==='pairing'){
  return <article className="soul-card" aria-label={`${soul.name}, pairing`} data-soul-state="pairing">
   {link.approvalId?<ApprovalCard key={link.approvalId} id={link.approvalId} signedIn={signedIn} embedded onDone={()=>{}}/>
    :<><Head soul={soul} title={title} share={share} copied={copied}/><p className="soul-meta"><span className="soul-status" data-status="pairing"><i aria-hidden="true"/>Pairing</span><StatusPlace text="waiting for your answer"/></p></>}
  </article>;
 }
 const owner=view==='owner',down=owner&&unavailable;
 // #1330: while the world is unavailable the last link is from before it: no Connected, no Reconnect box blaming the agent
 const connected=owner&&!down&&link?.state==='connected',disconnected=owner&&!down&&link?.state==='disconnected';
 const waiting=disconnected&&link!.reason==='approved-waiting'&&body?.state!=='zombie'&&body?.state!=='asleep';
 const sleeping=owner?disconnected:body?.state==='zombie'||body?.state==='asleep';
 const state=!owner?(body?.state??'unknown'):down?'unavailable':link?(waiting?'approved-waiting':link.state):'checking';
 // #6518: an owner's card always has the camera on its Soul's body (it is in the world: the card is drawn from it); with
 // its agent not connected it reads "Show where it is", and does what Follow does
 const followShown=camera&&(owner?!down||camera.following:true),showWhere=owner&&!connected;
 const why=owner&&!down?whyAway(body,soul.name):null;
 return <article className="soul-card" aria-labelledby="soul-card-name" data-soul-state={state} data-body={body?.state} data-sleeping={sleeping?'1':undefined}>
  <Head soul={soul} title={title} share={share} copied={copied}/>
  <p className="soul-meta">
   {down?<span className="soul-status" data-status="unavailable"><i aria-hidden="true"/>World unavailable</span>:owner?<OwnerStatus link={link} waiting={waiting} details={details} waited={waited} toggle={()=>setDetails(v=>!v)}/>:<VisitorStatus body={body}/>}
   <StatusPlace text={down?'':doing&&(!body||body.state==='awake')?`${doing}${place?` at ${place}`:''}`:!owner?visitorPhrase(body,place,t):waiting?(link?.since&&t-link.since<WAITING_PROMPT_MS?'approved just now':'approved'):disconnected&&!body?(link?.since?`since ${clockAt(link.since,t)}`:''):bodyPhrase(body,place,t)} title={body?.since?clockTitle(body.since):undefined}/>
   <VisitorFrom soulId={soul.id}/>
  </p>
  {why&&<p className="soul-dim soul-why" data-why-away={body!.state}>{why}</p>}
  {waited&&<p className="soul-dim soul-checking" role="status" data-checking-why={inbox?'agent':'mailbox'}>{checkingNote(!!inbox)}</p>}
  {slowedNow&&<p className="soul-slowed soul-dim" role="status" data-slowed={slowed!.reason}>{slowedNow}</p>}
  {connected&&details&&<LinkDetails name={soul.name} link={link!} here={here} prompt={prompt} disconnect={disconnect} clock={t} pairOpen={!!open?.pair}/>}
  {now&&<p className={'soul-now'+(sleeping?' soul-now-dim':'')} data-now="1"><q>{now.text}</q>{now.at>0&&<span className="soul-dim" title={clockTitle(now.at)}> · {ageText(now.at,t)}</span>}</p>}
  {waiting&&<WaitingNote name={soul.name} place={place} since={link!.since} prompt={prompt} clock={t}/>}
  {disconnected&&!waiting&&<ReconnectBox name={soul.name} link={link!} prompt={prompt} clock={t}/>}
  {!owner&&story&&story.length>0&&<SoulStory story={story}/>}
  <div className="soul-card-thread" data-soul-thread={soul.id}/>
  {(connected||(owner&&(mailbox||down)))&&send&&<SoulMessageBox name={soul.name} inbox={inbox} send={send} draftKey={`soul:${worldKey}:${soul.id}`} asks={asks}/>}
  {followShown&&<div className="soul-actions">
   <button className={camera.following?'soul-follow on':'soul-follow'} aria-pressed={camera.following} title={camera.following?'Stop following':showWhere?'Move the camera to this Soul and keep it there':'Keep the camera on this Soul'} onClick={camera.following?camera.stop:camera.follow}><svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="2.6" fill="currentColor"/><circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" strokeWidth="1.4"/></svg>{camera.following?'Following':showWhere?'Show where it is':camera.held?'Follow again':'Follow'}</button>
  </div>}
  {owner&&retire&&<RetireRow name={soul.name} retire={retire} asked={retireAsked} keep={keep}/>}
 </article>;
}

/** What the world's record shows of this Soul. Its texts are the Soul's or the world's: rendered as text only. */
function SoulStory({story}:{story:TimelineEntry[]}){
 return <details className="soul-story" data-soul-story="1" open><summary>Its story so far</summary><ol>{story.map((e,i)=><li key={`${e.real}-${i}`}>{storyLine(e)}</li>)}</ol></details>;
}
function Head({soul,title,share,copied}:{soul:PublicSoul;title:React.RefObject<HTMLHeadingElement|null>;share():void;copied:string}){
 return <>
  <div className="soul-card-portrait"><SoulAvatar soul={soul}/></div>
  <div className="soul-card-head">
   <h1 id="soul-card-name" ref={title} tabIndex={-1} title={soul.name}>{soul.name}</h1>
   {/* CARD-TRIM (Gene 2026-10-23 #17): Share is a paperclip by the name; it copies the Soul's public link */}
   <button className="soul-share" aria-label={`Copy a link to ${soul.name}`} title="Copy link" onClick={()=>void share()}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10.5 4.5v6a2.5 2.5 0 01-5 0V3.75a1.75 1.75 0 013.5 0V10a1 1 0 01-2 0V5" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round"/></svg></button>
   <span className="soul-copied" role="status" aria-live="polite">{copied==='ok'?'Link copied':copied==='failed'?'Copy unavailable':''}</span>
  </div>
  {soul.description&&<p className="soul-character">{soul.description}</p>}
 </>;
}
/** A small chevron (a text ▾ reads as a second dot next to the · separator at 13 px). */
const Chevron=({up,right}:{up:boolean;right?:boolean})=><svg className="soul-caret" data-caret={up?'up':right?'right':'down'} viewBox="0 0 10 10" aria-hidden="true"><path d={up?'M2 6.5 5 3.5 8 6.5':right?'M3.5 2 6.5 5 3.5 8':'M2 3.5 5 6.5 8 3.5'} fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round"/></svg>;
const StatusPlace=({text,title}:{text:string;title?:string})=>text?<span className="soul-place" title={title}><span className="soul-sep" aria-hidden="true"> · </span>{text}</span>:null;
/** How long an owner's card says Checking… before it says what it is waiting for. */
export const CHECKING_MS=10_000;
/** What a card still without its agent's state is waiting for: `reached`, the world's mailbox answered this page but the
 *  world has not said whether the agent is connected; else this page has not reached the mailbox. */
export const checkingNote=(reached:boolean)=>reached
 ?'Waiting for the world to say whether your agent is connected.'
 :'Waiting to reach this world’s mailbox, which says whether your agent is connected. Still trying.';
function OwnerStatus({link,waiting,details,waited,toggle}:{link:Link|null;waiting:boolean;details:boolean;waited:boolean;toggle():void}){
 if(!link)return <span className="soul-status" data-status="checking"><i aria-hidden="true"/>{waited?'Not known yet':'Checking…'}</span>;
 if(link.state==='connected')return <button type="button" className="soul-status soul-link" data-status="connected" aria-expanded={details} aria-controls="soul-link-details" title="Link details" onClick={toggle}><i aria-hidden="true"/>Connected<Chevron up={details}/></button>;
 return <span className="soul-status" data-status={waiting?'approved-waiting':'disconnected'}><i aria-hidden="true"/>Disconnected</span>;
}
function VisitorStatus({body}:{body:Body|null}){
 const word=bodyWord(body);
 return word?<span className="soul-status" data-status={word.toLowerCase()}><i aria-hidden="true"/>{word}</span>:null;
}
function useCopy(text:string){
 const [state,setState]=useState<''|'ok'|'failed'>('');
 useEffect(()=>{if(!state)return;const k=setTimeout(()=>setState(''),2000);return()=>clearTimeout(k);},[state]);
 return [state,async()=>{try{await navigator.clipboard.writeText(text);setState('ok');}catch{setState('failed');}}] as const;
}
function PromptCopy({prompt}:{prompt:string}){
 const [state,copy]=useCopy(prompt);
 return <><p className="soul-prompt" aria-label="Start prompt">{prompt}</p>
  <button type="button" className="soul-pill fill" onClick={()=>void copy()}>{state==='ok'?'Copied':'Copy prompt'}</button>
  {state==='failed'&&<span className="soul-dim" role="status"> Copy unavailable: select the prompt above.</span>}</>;
}
/** #3375: Retire asks once, in the card (the same question the Advanced tools ask), then retires for good. */
function RetireRow({name,retire,asked=false,keep}:{name:string;retire():Promise<boolean>;asked?:boolean;keep?():Promise<boolean>}){
 const [asking,setAsking]=useState(asked),[busy,setBusy]=useState(false),[note,setNote]=useState(''),[gone,setGone]=useState(false);
 const go=async()=>{if(busy)return;setBusy(true);setNote('');try{if(await retire()){setGone(true);setAsking(false);}else setNote('Not retired. Try again in a moment.');}catch{setNote('Not retired. Try again in a moment.');}finally{setBusy(false);}};
 // its agent asked: Keep answers it (the agent's `retire wait` hears it), and stays open until that is done
 const stay=async()=>{if(busy)return;if(!asked||!keep){setAsking(false);return;}setBusy(true);setNote('');
  try{if(await keep()){setAsking(false);setNote(`Kept. ${name}’s agent is told.`);}else setNote('Not answered. Try again in a moment.');}catch{setNote('Not answered. Try again in a moment.');}finally{setBusy(false);}};
 useEffect(()=>{if(asked)setAsking(true);},[asked]);
 if(gone)return <div className="soul-retire" data-retire="done"><span className="soul-dim" role="status">{name} is retired and has left for good.</span></div>;
 return <div className="soul-retire" data-retire={asking?'asking':undefined}>
  {asking?<>{asked&&<p className="soul-box-text" data-retire-asked="1">{name}’s agent asked to retire {name}.</p>}<p className="soul-box-text" role="alert">{retireQuestion(name)}</p>
   <div className="soul-box-actions"><button type="button" className="soul-pill fill" disabled={busy} onClick={()=>void go()}>Retire for good</button><button type="button" className="soul-pill quiet" disabled={busy} onClick={()=>void stay()}>Keep {name}</button></div></>
  :<button type="button" className="soul-pill quiet" onClick={()=>{setNote('');setAsking(true);}}>Retire</button>}
  {note&&<span className="soul-dim" role="status">{note}</span>}
 </div>;
}
function LinkDetails({name,link,here,prompt,disconnect,clock,pairOpen}:{name:string;link:Link;here:AgentHere|null;prompt:string;disconnect?():Promise<boolean>;clock:number;pairOpen:boolean}){
 const [pair,setPair]=useState(pairOpen),[busy,setBusy]=useState(false),[note,setNote]=useState('');
 const off=async()=>{if(!disconnect||busy)return;setBusy(true);setNote('');
  try{setNote(await disconnect()?`Disconnected. ${name} stays where it is.`:'Not confirmed. Check again in a moment.');}catch{setNote('Not confirmed. Check again in a moment.');}finally{setBusy(false);}};
 return <div className="soul-box" id="soul-link-details" data-link-details="1">
  <p className="soul-box-title">Held by your agent</p>
  <p className="soul-dim soul-box-line">{holderLine(link,here,clock)}</p>
  <div className="soul-box-actions">
   <button type="button" className="soul-pill" disabled={busy} onClick={()=>void off()}>Disconnect</button>
   <button type="button" className="soul-pill quiet" aria-expanded={pair} onClick={()=>setPair(v=>!v)}>Pair another session<Chevron up={pair} right={!pair}/></button>
  </div>
  {pair&&<><p className="soul-box-text">Give this to the agent that should take over. Its request shows up here; approving it disconnects the current one.</p><PromptCopy prompt={prompt}/></>}
  {note&&<p className="soul-box-text" role="status">{note}</p>}
 </div>;
}
function ReconnectBox({name,link,prompt,clock}:{name:string;link:Link;prompt:string;clock:number}){
 const {why,ask}=reconnectSentence(name,link,clock);
 return <div className="soul-box soul-reconnect" data-reconnect="1">
  <p className="soul-dim soul-box-line" data-reconnect-why="1">{why}</p>
  <p className="soul-box-text">{ask}</p>
  <PromptCopy prompt={prompt}/>
 </div>;
}
function WaitingNote({name,place,since,prompt,clock}:{name:string;place:string|null;since:number|null;prompt:string;clock:number}){
 const [state,copy]=useCopy(prompt);
 const late=since==null||clock-since>=WAITING_PROMPT_MS;
 return <div className="soul-waiting" data-waiting="1">
  <p className="soul-box-text">{name} is standing {place?`at ${place}`:'at the arrival point'}. Waiting for the agent to start listening…</p>
  {late&&<p className="soul-dim soul-box-text">Still here after a minute? Tell the agent to continue, or <button type="button" className="soul-pill small" onClick={()=>void copy()}>{state==='ok'?'copied':'copy the prompt'}</button> again.</p>}
 </div>;
}
