// `help`'s text that is not a page (part of the thin command, souls.mjs, moved here by #6098). K32 (#6083): the
// topics are pages now, `help/<topic>.md` (help/pages.mjs); what stays here is the listening offer.

/**
 * #5921: the listening offer, asked once (`listening` answers it while null). The rest of what was `help listening`
 * is the automation page (`help listening` prints it) and the harnesses page.
 */
export const LISTENING_OFFER = 'May I keep a live listener running in this chat, so I answer messages from your Soul\'s page and its wake-ups within seconds? It runs only while this chat is open, writes nothing outside the Soul\'s folder, and you can stop it any time by saying \'stop listening\'.';
