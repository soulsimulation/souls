import {worldTitle} from './world-title.ts';
import {approvalFromHash} from './approval-link.ts';
import {soulFromFragment,soulFragment} from './soul-link.ts';
/** Sign-in is part of the shared world chrome; public viewing remains unsigned. */
export const AUTH_UI=true;
/** `devSignIn`: new (world-engine) worlds only — local dev sign-in (dev auth, no provider) shows the same Sign in
 * button there. Old worlds pass nothing and keep main's (e8) rule exactly. */
export function configuredSignIn(cfg:{authProvider?:'clerk'|'privy'|'none';privyAppId?:string;clerkPublishableKey?:string;clerkIssuer?:string;devAuth?:boolean},devSignIn=false){
 if(cfg.authProvider==='none')return false;
 return cfg.authProvider==='clerk'?!!cfg.clerkPublishableKey&&!!cfg.clerkIssuer:!!cfg.privyAppId||devSignIn&&!!cfg.devAuth;
}

/** A Soul's name as the directory keeps it (`is_name`, v2/crates/directoryd/src/pairing/mod.rs), trimmed: at least one
 * character and none a control character; the New Soul dialog allows at most 32 (#6565). */
export const SOUL_NAME_MAX=32;
export function soulNameOk(name:string):boolean{
 const n=[...name.trim()];
 return n.length>=1&&n.length<=SOUL_NAME_MAX&&!n.some(c=>/\p{Cc}/u.test(c));
}
/** #6565: the one line that sends a person's agent to make a Soul, the same on the New Soul dialog, the home page, the
 * docs and the README. With a name the directory's rule accepts, it names the Soul; otherwise the agent chooses one. */
/** #7547: the line's second sentence. The owner says what the Soul looks like (optional): the agent asks before the Soul
 * arrives and sets the look itself; a photo is read on the owner's machine and only the look's params reach the world. */
export const LOOK_ASK='First ask me what it looks like, in words or a photo (the photo stays here: only the look goes to the world), and give it that look with `look set` as soon as it arrives (`help looks`); if I say nothing, give it a look that fits who it is.';
export function agentOnboarding(worldUrl:string,worldName?:string,windowCode?:string|null,name?:string|null){
 // The world slug is the path's first `/w/<slug>` (a launcher base such as `/worlds` may precede it).
 const base=worldUrl.replace(/\/+$/,''),key=new URL(base).pathname.match(/\/w\/([a-z][a-z0-9-]{0,31})(?:\/|$)/)?.[1];
 const world=worldTitle(worldName,key);
 // lane PUX: the signed-in window's code, so the agent's request comes up in this window (instructions.md?for=CODE)
 const instructionsUrl=base+'/instructions.md'+(windowCode&&/^[A-HJ-NP-Z2-9]{4}-[A-HJ-NP-Z2-9]{4}$/.test(windowCode)?'?for='+windowCode:'');
 const soul=name&&soulNameOk(name)?name.trim():null;
 return {world,instructionsUrl,name:soul,text:`Read ${instructionsUrl} and make me a Soul${soul?` named ${soul}`:''} in ${world}. ${LOOK_ASK}`};
}

/** The app's path prefix: '' (root build) or e.g. '/worlds' (launcher `--base /worlds`); see base-path.ts. */
const basePrefix=/^(?:\/[a-z0-9][a-z0-9-]{0,31})*$/;
/** The old root-path worlds, whose rules stay main's (e8) exactly. */
const oldWorldPath=/^\/w\/(eden|mars|littlemartians|toy)\/?$/;
/** `path` is exactly `<base>/w/<slug>` (optional trailing slash): a world page under this build's prefix.
 * With base '' and an old world key this is main's check, unchanged. */
export function isWorldPath(path:string,base='',trailingSlash=false){
 if(!basePrefix.test(base)||!path.startsWith(base+'/'))return false;
 return (trailingSlash?/^\/w\/[a-z][a-z0-9-]{0,31}\/?$/:/^\/w\/[a-z][a-z0-9-]{0,31}$/).test(path.slice(base.length));
}
/** Authentication comes from server configuration, never request-derived publicUrl.
 * New worlds: any launcher world slug under the build prefix, and a god pairing link (#godpair/CODE) survives the hop. */
export function clerkOriginRoute(authenticationOrigin:string|undefined,currentOrigin:string,path:string,hash='',base=''){
 let origin:URL;try{origin=new URL(authenticationOrigin??'');}catch{return {initialize:false,signInUrl:null};}
 if(origin.origin!==authenticationOrigin||origin.username||origin.password||!['https:','http:'].includes(origin.protocol)||origin.protocol==='http:'&&!['localhost','127.0.0.1','[::1]'].includes(origin.hostname)||!isWorldPath(path,base,true))return {initialize:false,signInUrl:null};
 const oldWorld=base===''&&oldWorldPath.test(path);
 const approval=approvalFromHash(hash),soul=soulFromFragment(hash);
 const fragment=approval?'#approve/'+approval:!oldWorld&&/^#godpair\/[A-Z0-9]{4}-[A-Z0-9]{4}$/.test(hash)?hash:soul?'#'+soulFragment(soul):hash==='#join'?'#join':'#watch';
 return {initialize:currentOrigin===origin.origin,signInUrl:origin.origin+path.replace(/\/$/,'')+fragment};
}
/** Whether a Clerk world page needs Clerk now (#2516 `worldClerkNow`): Clerk's own redirect parameters, a fragment
 *  that is a sign-in step (approval, pairing, join, a tab) rather than watching or a Soul link, or a browser that is
 *  probably signed in. */
export function clerkNow(href:string,hash:string,cookie=''):boolean{
 return /[?&#]__clerk|__session=|__dev_session/.test(href)||!(hash===''||hash==='#'||hash==='#watch'||!!soulFromFragment(hash))||clerkSignedInHint(cookie);
}
/** Clerk's own "client updated at" cookie on the app's domain (`__client_uat`, or `__client_uat_<suffix>`): non-zero
 *  when this browser holds a signed-in session. Only a hint for when to load Clerk; Clerk itself decides. */
export function clerkSignedInHint(cookie:string):boolean{return /(?:^|;\s*)__client_uat(?:_[^=;]*)?=[1-9]/.test(cookie);}
/** The launcher homepage (`<base>/`) mounts Clerk only on the configured origin too. */
export function clerkHomeRoute(authenticationOrigin:string|undefined,currentOrigin:string,base=''){
 let origin:URL;try{origin=new URL(authenticationOrigin??'');}catch{return {initialize:false,signInUrl:null};}
 if(origin.origin!==authenticationOrigin||origin.username||origin.password||!['https:','http:'].includes(origin.protocol)||origin.protocol==='http:'&&!['localhost','127.0.0.1','[::1]'].includes(origin.hostname))return {initialize:false,signInUrl:null};
 if(!basePrefix.test(base))return {initialize:false,signInUrl:null};
 return {initialize:currentOrigin===origin.origin,signInUrl:origin.origin+base+'/'};
}
/** #2464: whether the launcher homepage mounts Clerk at once. A signed-out satellite's Clerk leaves for the primary's
 *  sync and loads the page a second time (every signed-out visit), so only for Clerk's own redirect parameters, a browser
 *  that is probably signed in, or a sign-in the person asked for in the last ten minutes (`askedAt`). */
export function homeClerkNow(href:string,cookie:string,askedAt:number|null,now:number):boolean{
 return /[?&#]__clerk/.test(href)||clerkSignedInHint(cookie)||askedAt!==null&&now-askedAt>=0&&now-askedAt<600_000;
}
/** #2516: a sign-in the person asked for on a world page (Sign in, New Soul, a claim), kept in `sessionStorage` across
 *  Clerk's sync and the primary's sign-in page: `{t, sent}`, `sent` once the sign-in page was opened. index.html's
 *  `clerk-presync` reads the same key. */
export const WORLD_SIGNIN='soul.world-signin';
/** #2516: whether a world page loads Clerk, and so (signed out on a satellite) whether `clerk-presync` syncs first.
 *  `clerkNow`, or a sign-in asked for on this tab in the last ten minutes. Otherwise Clerk is never fetched: an
 *  anonymous visit loads once and never calls the provider. index.html's `clerk-presync` is the same rule in plain JS. */
export function worldClerkNow(href:string,hash:string,cookie:string,askedAt:number|null,now:number):boolean{
 return clerkNow(href,hash,cookie)||signInAsked(askedAt,now);
}
/** A sign-in asked for at `askedAt` still counts (ten minutes; never one from the future). */
export function signInAsked(askedAt:number|null,now:number):boolean{return askedAt!==null&&now-askedAt>=0&&now-askedAt<600_000;}
export function unsignedPreviewAuth(signInUrl:string|null,login:()=>void){return {ready:true,authed:false,label:null,signInUrl:signInUrl??undefined,login,logout:()=>{},getToken:async()=>null,debug:{privyUserId:null,wallet:null,linked:[]}};}
