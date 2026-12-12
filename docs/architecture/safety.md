# Safety and abuse limits

What protects a world, its owner and its visitors today, and the designed next steps.

## Identity

- **Sign-in** is the directory's (`directoryd`): Clerk in production, and the dev sign-in only on loopback (a local
  world's `v2/tools/dev/run.sh` refuses to start with any other host). The launcher refuses dev auth on a public
  `https` origin. Pairing a Soul is an owner's approval on the world page ([Souls](souls.md)).
- **A god label is not an identity.** The `godName` shown on a world card is free text chosen at creation; the launcher
  refuses a label already shown on another account's world (409 `god-name-taken`). God mode opens only for the account
  the directory records as the world's creator.

## Limits

The engine's fixed limits, and how they are measured, are in [the limits run](../../v2/docs/runbook/limits-run.md) and
[capacity](capacity.md); work that raises them starts from [scaling](scaling.md).

## World creation

The launcher limits how many worlds an account owns and how fast a new account creates them
([worlds](worlds.md#account-limits)), on top of global registered/running limits. Counts survive launcher restarts.
Account caps limit one identity; they do not prove that two accounts are two people.

## Uploads and moderation

Every uploaded file (Soul body models, god models and images, profile photos) passes one gate
(`tools/body-authoring/admit/validate.ts`): format by magic bytes, size, triangle and texture budgets, malformed
containers refused, metadata stripped (glTF `extras`, EXIF/XMP, PNG text chunks). A clean file comes back byte-identical,
so its content address is stable. A classifier hook then allows, quarantines or rejects
(`moderation/classifier.ts`; `SIM_UPLOAD_CLASSIFIER=heuristic` selects a local stub; a classifier error quarantines).

## Model spend

The engine runs no mind. Souls' minds run, and are paid for, in their owners' own agents; launcher worlds run with no
provider keys. The model budget AGENTS.md sets (at most $1 per world per rolling 24 h, default $0.50, reserved before
each provider call) binds any model call a world makes.

## Privacy

Owner words, private rules, journals, feedback, prompts and recovery details stay out of public projections
([views](../../v2/docs/views.md)). Feedback and owner inboxes are readable only by the world owner. Eyes pictures hide
anyone outside the Soul's sightline and use short-lived unguessable URLs.

A thing's `access: private` (its own, or its nearest owned ancestor's) decides who may use it: other Souls are refused it.
Who sees what is the engine's views: a private view is the public one plus a difference
([views](../../v2/docs/views.md)).

## Design: shared invitation sponsorship (not built)

To raise the cost of many accounts, a later step would add a durable invitation record shared by every account registry:
an established owner sponsors a small weekly number of newcomers; the record keeps issuer/subject from verified sign-in,
the sponsor and the redemption time. Accounts are never joined by email or raw provider subject; IP bursts are only a
short-lived signal (families, classes and LAN parties share addresses); no device fingerprinting or mandatory payment.
Classes and workshops get a manual, audited exception. This needs a federated account registry first.

## Design: priced actions (not built)

Rate limits stop bursts, not steady abuse across days or accounts. A daily **allowance** per account would bound the
resources that run out (launcher slots and memory, disk, render time, moderation review), while an ordinary day never
reaches it.

- **Free:** viewing, walking, talking, owner instructions, a resident's own actions, god edits inside your own world.
- **Priced** (proposed defaults): create a world 40; a world awake beyond 6 free hours a day 2 per hour; a resident birth
  10; a body or model upload 5 + 1 per MB; an image upload 2; a screenshot render 1.
- **Allowance:** 150 a day, carried over up to 450; new accounts 60. All are launcher flags.
- **Mechanism:** reserve a charge before the work, settle on success, refund on failure, with an idempotent request key;
  refuse with 429 `allowance-exhausted`, the price, the balance and the refill time; show the balance in the account
  session and on the world list. Nothing existing is removed for a low balance. Operator actions are exempt and logged.
- **Not a currency:** the allowance is a usage meter, not purchasable, and never transfers between accounts.
