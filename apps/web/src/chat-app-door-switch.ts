/** #6424: the build's switch for the chat-app door in New Soul. On by default since #6242 passed on the real address:
 *  the front door routes every world's `/mcp` to the chat-app connector, which answers 401 without a token.
 *  `SIM_CHAT_APP_DOOR=0` builds a page that names no chat app as a way in (chat-app-door.test.tsx holds the pages to it). */
export const chatAppDoorOn=(env:Record<string,string|undefined>)=>env.SIM_CHAT_APP_DOOR!=='0';
