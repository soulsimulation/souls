import {completedIntent} from './build-case.mjs';

// The public CLI sends one exact act and waits for its native receipt.
export async function sendBuildAct(seat, request) {
  return completedIntent(await seat.cli('act', '--request-json', JSON.stringify(request)));
}
