// #7074: a drawn portrait as the directory takes it (`POST /v1/account/souls/portrait`), shared by the world page's
// keeper (portrait-keeper.ts) and the home's (god-ui/home-portraits.ts, #7598) without either pulling in the other.
const PNG = /^data:image\/png;base64,([A-Za-z0-9+/]+=*)$/;

/** A drawn portrait's `data:` URL as the directory takes it (base64url, no padding), or null for anything but a PNG. */
export function portraitBody(url: string): string | null {
  const b = PNG.exec(url)?.[1];
  return b ? b.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '') : null;
}
