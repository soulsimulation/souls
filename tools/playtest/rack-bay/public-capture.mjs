// Observe the page's public replica. This retains exact public record bytes,
// including fields the renderer does not use; it sends nothing to the world.
export function observePlayer(Player) {
  let current = null;
  const originals = new Map();
  for (const name of ['play', 'playDeferred', 'snapshot']) {
    const original = Player.prototype[name];
    if (typeof original !== 'function') continue;
    originals.set(name, original);
    Player.prototype[name] = function (...args) {
      const answer = original.apply(this, args);
      current = this;
      return answer;
    };
  }
  return {
    read() {
      if (!current) throw new Error('public replica has not been observed');
      return new Uint8Array(originals.get('snapshot').call(current));
    },
    close() {
      for (const [name, original] of originals) Player.prototype[name] = original;
      current = null;
    },
  };
}
