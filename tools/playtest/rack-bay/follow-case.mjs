// Ordinary social following; the follower receives no motion commands after joining.
export async function runFollowScene({seats, begin, observe, wait = ms => new Promise(r => setTimeout(r, ms))}) {
  const commands = [], samples = [];
  const ask = async (who, ...args) => {
    const answer = await seats[who].cli(...args);
    commands.push({who, args, answer});
    if (!answer?.ok || answer.phase === 'refused') throw Error('focused follow command refused');
  };
  await ask('leader', 'walk', '3,0', '--wait');
  await ask('stranger', 'walk', '3,2', '--wait');
  await ask('follower', 'together', 'offer', 'follow', seats.leader.info().body);
  await ask('leader', 'together', 'accept', 'follow');
  await begin();
  samples.push(await observe());
  for (const point of ['3,4', '-2,4']) {
    await ask('leader', 'walk', point, '--wait');
    await wait(5000);
    samples.push(await observe());
  }
  return {commands, samples};
}
