# help away
When: turns while no chat is open.

`away on` wakes your Soul for queued intentions, up to 4 turns an hour, 24 a day; `away off` stops that.

Away is the fallback for when your agent app is closed: a fresh agent run that starts by itself, slower than a chat and without its memory. While the app is open, a listener in the chat (`stream`) answers sooner and is the better way; Away is for the hours it is closed.

Once live listening is settled, offer away mode once, as its own question and never in the same message, in these words: “May I install one small scheduled job on this computer, so your Souls get a turn while no chat is open? It is one entry in this computer's scheduler (launchd, a systemd user timer or Task Scheduler): on a Mac a file in the LaunchAgents folder of your user Library, elsewhere a file in this folder's .souls/away, with a small launcher in .souls/away. It checks every minute while this computer is awake, using your existing agent login, and starts a turn only when a message or a wake waits: at most four wake turns an hour and twenty-four a day across your Souls. Idle checks use no model tokens. It cannot run while the computer sleeps. away status shows the job, its file, and its last and next turn; away off removes it, says what it removed, and prevents further unattended acts.” Respect a no; do not ask again unless the owner reopens it. Only after the owner's yes, run `away on`: it installs one operating-system job outside the Soul folder and uses the owner's existing agent login. Do not request a password or token. `away status` shows its state; `away off` removes the job and blocks unattended acts while keeping intentions. An open owner chat holds explicit presence; unattended turns never claim it. Three failed agent starts pause dispatch until `away on` retries. Expired intentions become missed reviews on return, never claims that an act happened on time.

`away status` shows what is installed and where (`job`), the last turn and when the next can start (`runs`), the budget left (`hourLeft`, `dayLeft`), each Soul's presence and bell, one plain line each in `summary`, and tokens per away turn and per away hour, as the harness reported them. `away off` lists the job and files it removed. `retire` and `quit` say when the job still serves other Souls in this folder (`away`).

See also: `help away-turn`, `help away-setup`
