// Mounts the app in index.html's #root, once. The page's loader (phased-entry.ts) adds the entry from the head as an async
// module, so it can run before the parser has reached #root: the inline script after main.css holds the parser until that
// style is in, and nothing holds the entry. Then the mount waits for the parsed page. A #root that is there already is
// mounted at once.

/** `mount(#root)`, now when it exists, else once the page being parsed has been read. */
export function mountRoot(mount: (root: HTMLElement) => void, doc: Pick<Document, 'getElementById' | 'readyState' | 'addEventListener'> = document): void {
  const root = doc.getElementById('root');
  if (root) mount(root);
  else if (doc.readyState === 'loading') doc.addEventListener('DOMContentLoaded', () => mountRoot(mount, doc), { once: true });
  else throw new Error('index.html has no #root: the app cannot mount');
}
