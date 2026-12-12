// Isolated UI fixture: real account component/hooks, synthetic directory and session only.
import { createRoot } from 'react-dom/client';
import { useSession, publishSession } from '../../src/auth-session.ts';
import { SoulAccount } from '../../src/SoulAccount.tsx';
import { useV2AccountSouls, useV2OwnedSouls } from '../../src/v2-engine/owner-mailbox.ts';
import type { AuthCtx } from '../../src/Shell.tsx';
import type { Souls, Api } from '../../src/useSouls.ts';
const api: Api = async () => { throw Error('Legacy account API must not be used'); };
const sim = { me: null, conn: { replica: { souls: new Map() } } } as unknown as Souls;
function App() {
  const s=useSession(), rows=useV2AccountSouls(), owned=useV2OwnedSouls();
  const auth={...s,debug:{accountIdentity:s.scope}} as AuthCtx;
  return <><nav aria-label="Account names">{rows.map(x=><span key={x.id}>{x.name} </span>)}</nav><output id="owned" hidden>{owned.join(',')}</output>
    <SoulAccount sim={sim} auth={auth} api={api} select={()=>{throw Error('No body to select');}} pairCode={null} clearPair={()=>{}}/></>;
}
function signIn(scope:string|null){publishSession({mode:'clerk',ready:true,authed:!!scope,scope,label:'Shared display label',getToken:async()=>scope?`fixture-${scope}`:null,login(){},logout(){}});}
Object.assign(window,{accountFixture:{signIn}});
signIn('a');createRoot(document.getElementById('root')!).render(<App/>);
