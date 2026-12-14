---
name: first-day
description: Walk a brand-new person's first day on Souls, end to end, on the real site with a naive agent and a real browser - discover Souls, open Eden, New Soul, paste the prompt into a fresh agent that knows nothing of this repo, approve on the page, see the Soul at once, give it instructions and watch it obey. Use before announcing any release, after every deploy, and whenever someone says onboarding, pairing, "new Soul", "first run" or "first day" is broken. A release is not done until this passes.
---

# First day

This is the release's first check. It tests what a new person does, not what the engine does. Every step is judged
by **what is on the screen**, never by what a client, a log or another agent reports. "The client says paired" is not
a pass; "I see my Soul, named, and it walked where I told it to" is.

Run it yourself (the coordinator), or give it whole to one subagent. Do not split it.

## Before you start

- **Target:** production `https://soul.game` after a deploy, or the local prod-like stack before a release
  (`tools/playtest/arena/new-engine/old-page.mjs`, then the same steps against its address). Both must pass.
- **On soul.game it runs in GitHub:** every real release runs it after its look (release.yml's job `first-day`), and
  `gh workflow run first-day.yml --ref main` runs it by itself. Read the verdict in the run's summary and look at the
  stills in its artifact yourself.
- **The owner:** the marked test person, signed in by a one-time ticket (`tools/release/test-person.mjs`, the same
  sign-in as the release look; the key stays in GitHub's production environment). No one ever signs in by hand for
  this walk, and no browser profile is kept signed in. Locally the page's dev sign-in names the test person. Never use
  Gene's own account or Chrome. Its Souls are retired and its worlds archived at the end of every walk.
- **The naive agent:** a fresh Claude Code session that has never seen this repository:
  - an empty folder outside this repository's checkout, e.g. `mktemp -d` under the scratchpad;
  - a home folder of its own: `HOME` is a new empty folder (so `~/.souls` is the walk's, never yours, and the agent's
    first command finds no client), with an empty `~/.claude` of its own: never `CLAUDE_CONFIG_DIR` pointed at your
    configuration, whose settings, sandbox and rules made #8124's seats refuse (#8239). On macOS the home links your
    login keychain, where the app's sign-in is; its working folder is inside that home;
  - its model sign-in: in GitHub the repository secret `CLAUDE_CODE_OAUTH_TOKEN` (the long-lived token
    `claude setup-token` prints; without it the job says `not set up`); on a workstation whose keychain cannot store a
    login, export the same before the walk. It passes to the agent and is cut from every log, transcript and
    report. The walk's first log line names the route it found (`sign-in: token` or `sign-in: login keychain`), never the token;
  - `claude -p --setting-sources project --permission-mode default --permission-prompt-tool mcp__person__answer
    --output-format stream-json --verbose` run in that folder, so no hooks, plugins, user settings or this repo's
    `AGENTS.md` reach it, and every approval dialog the app would show goes to the person's hand
    (`tools/first-day/hand.mjs`), which counts it and answers allow. After the first ask for the client's command it
    remembers its first two words (`node ~/.souls/soul.mjs`), as the real dialog does. `--auto` runs it with
    `--permission-mode auto` instead: faster, no dialogs to count. In both modes the agent starts as a newcomer's
    default: its own home with an empty `~/.claude` (nothing of the tester's settings, sandbox or rules), signed in
    through the login keychain its home links, or the tester's long-lived token; and no allow rule, since the walk
    measures a newcomer's prompts and refusals;
  - a refusal by the agent's safety check or its permissions ends the walk at once: nothing is typed back, no rule is
    added, and the report names the refusal with its text (#8238). A script never answers a safety refusal;
  - check its first event in the transcript: no memory file and no instruction file from the home folder or this repository loaded.
    If any is, the run is contaminated: fix the isolation, start again.
  - Give it only what a person would paste: the prompt the page's New Soul button shows. Nothing else.
  - From "I approved it." on, keep that one session open for every later ask, as a person does
    (`tools/first-day/first-day.mjs` writes each ask to one `claude -p --input-format stream-json` process). A new
    process per ask adds its start-up and the agent redoing `cd`, `pwd` and `listen --follow` to every reaction time.
- **Someone near:** "say hello to whoever is near" needs somebody there at any hour, so the runner brings a second Soul of
  the test person's (`Companion`, no model, `tools/first-day/company.mjs`) beside the person's just before that ask, and
  retires it at the end. The naive agent is told nothing of it and it counts in none of the numbers. When it cannot
  come, the step is `not measured`, with why: that is not a pass.
- **Recording:** an uncut real-speed screen video of the page from step 2 to the end, plus a screenshot at each
  step. Keep everything under `.local/first-day/<UTC stamp>/`.

## The steps

Each step has a pass mark and a time limit. Note the time each one took. A step that fails is reported with its
screenshot and the exact text on the screen; do not work around it and carry on as if it passed.

| # | Do | Pass when you SEE |
|---|---|---|
| 1 | Open `https://soul.game/` in a fresh tab, storage cleared, signed out. | The home page explains Souls and shows Eden, within 10 s. |
| 2 | Click Eden. | The world draws, Live, Souls moving or resting, within 15 s. No error banner. |
| 3 | Sign in as the test person (the ticket on soul.game, the dev sign-in locally), then click **New Soul**. Also try New Soul signed out first. | Signed out: a clear sign-in step, no dead end. Signed in: a prompt to copy, in plain words. |
| 4 | Paste that prompt, and only that prompt, as the naive agent's first message. Let it work. Answer only its own questions, the way a new person would ("yes", "go ahead"); click Yes on each dialog its app shows. A refusal by its safety check or permissions ends the walk: type nothing back, change no permission. | The agent gets to "approve your Soul" without you opening a terminal or running a command yourself. Record every refusal by a safety check, verbatim. |
| 5 | Watch the Eden page you already have open from the paste on. The card may come while the agent's command still runs (`pair --wait`). | The approval card appears **on that page**, naming the Soul. Having to open a separate link is a FAIL (note it, then use the link to continue). |
| 6 | Approve. If the agent has ended its turn and waits for you, tell it "I approved it." (a typed reply, counted); if its command was still running, type nothing. Then send nothing until the Soul has moved and acted on its own (or 5 minutes have passed): those are the clocks. | Within 30 s: the Soul stands in the world, the page tells you it is arriving until it does, the camera goes to it, it has a name (or the page or agent asks for one), and it is under **your Souls** in the navbar. Its `#soul/<id>` link, opened in a new tab, puts the camera on it. |
| 7 | Tell the naive agent, one at a time, in plain words: "walk to the fountain", "go to the fire", "say hello to whoever is near", "sit in an armchair", "take a book and read it", "dance for a minute". Also send "go explore" from the Soul's own card on the page. | Each time, within 15 s, you see it on the page, looking right: it walks there and ends facing the thing; its words appear above it; it sits facing out of the seat, legs in front, nothing through the furniture; the book is in its hands; it dances without stopping for the whole minute; the card's message reaches the agent and the card shows the agent as connected. The agent's own report alone is not a pass. |
| 8 | Reload the page and come back to the Soul. | It is still yours, still named, still where it was. |

## What a run counts (targets)

Three paths in one report: **Watch** (signed out: the home page, a click on Eden), **Soul** (New Soul to a Soul that
moves and acts on its own), **World** (`+ New world` to the first thing the creator's agent placed; no Soul in it).
The headline numbers are **prompts** (approval dialogs the agent's app showed) and **clicks** (every owner action: a
click on the page, a click on a dialog, a typed reply). Seconds and bytes come after them. Targets are reported as met
or missed; they do not fail a release. After three releases in a row that meet them, the coordinator proposes to the
owner that they do.

| Path | Target |
|---|---|
| Soul | at most 3 prompts (the page, the program, the download) |
| Soul | at most 5 clicks, no typed reply |
| Soul | `tMoving` (1.5 m from where it first stood) within 120 s of the paste |
| Soul | `tActing` (an activity other than idle, walk or posture) within 300 s of the paste |
| Soul | at most 4,700 bytes read before the first act (the first client command) |
| Soul | a later command shows 0 prompts |
| Soul | a second Soul: 0 prompts and at most 1 click (not measured by the walk yet) |
| World | the first placed thing within 180 s of the paste |

The clocks: `tLanding` (open `/` to the first frame that differs from the one before), `tLive` (click on Eden to the
Live pill), `tCard`, `tVisible`, `tMoving`, `tActing` (from the paste), `tDrawn` (Create to the new world drawn),
`tConnected` and `tPlaced` (from the paste of the God line). Step 7's asks and the explore phase run after the clocks
stop. A clean run (`node tools/first-day/first-day.mjs`, explore phase off unless `--explore all`) takes at most 15
minutes and archives every world it made.

## Report

The paths table first (prompts, clicks, typed replies, the clocks, bytes, then the targets met or missed and the
commands by shape), then one table: step, pass or fail, seconds, what was on the screen, screenshot path. Then the naive agent's transcript
path, the video path, and every safety-check refusal it hit. Put the table in the release's notes and on Gene's
page. Any FAIL means the release is not done: fix it first, as an emergency, then run this again from step 1.

## Rules that come from failures

- 25 Nov 2026, 0.135: every step from 3 to 7 failed while every engine check passed. The pair link returned 403,
  no card appeared on the page, the approved Soul was never born (nothing sent its first act), the navbar was empty,
  and the coordinator told Gene "your Soul is now in Eden" from another agent's signed-out reading. Never again:
  look yourself, signed in as the owner, before saying it works.
- The same night, once a Soul existed: dancing stopped and started every few seconds, it walked to the fire and
  faced away, it held a book at its hip through its leg, it sat in an armchair facing the backrest with its legs
  through it, the card's message box said "no-mailbox", and the world's stream froze for minutes while offsite
  storage stalled. Step 7 checks each of these by eye.
