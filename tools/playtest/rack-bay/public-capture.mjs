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
      if (!current) throw new Error('public replica not observed');
      return new Uint8Array(originals.get('snapshot').call(current));
    },
    close() {
      for (const [name, original] of originals) Player.prototype[name] = original;
      current = null;
    },
  };
}

// PublicPlayer in the native observer consumes these same bytes incrementally.
// It retains link ownership and opaque references that a render snapshot omits.
export function observePublicStream(Player) {
  let pending = [], current = null;
  const originalStart = Player.fromBaseline, originals = new Map();
  const hex = bytes => Buffer.from(bytes).toString('hex');
  Player.fromBaseline = function (header, baseline) {
    const player = originalStart.call(this, header, baseline);
    current = player;
    pending.push({op: 'baseline', header: hex(header), baseline: hex(baseline)});
    return player;
  };
  for (const method of ['play', 'playDeferred', 'cross', 'verify']) {
    const original = Player.prototype[method];
    originals.set(method, original);
    Player.prototype[method] = function (...args) {
      const result = original.apply(this, args);
      if (this !== current) throw new Error('public capture requires an observed baseline');
      pending.push(method === 'cross' ? {op: 'cross', generation: args[0], digest: args[1]} :
        method === 'verify' ? {op: 'verify'} : {op: 'part', bytes: hex(args[0]), deferred: method === 'playDeferred'});
      return result;
    };
  }
  return {
    drain() { const result = pending; pending = []; return result; },
    close() {
      Player.fromBaseline = originalStart;
      for (const [name, original] of originals) Player.prototype[name] = original;
      current = null; pending = [];
    },
  };
}
