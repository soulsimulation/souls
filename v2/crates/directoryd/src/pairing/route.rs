//! Pairing over HTTP (W2). Bodies are JSON both ways; the card is the one HTML page.
//!
//! - `POST /v1/pair/request` `{secret_hash, device, label, soul | new: true, world, scope: "soul", force?, name?,
//!   look?}`, or
//!   a creator's `{secret_hash, device, label, creator | soul, world, scope: "creator", force?}` (G7) →
//!   `{code, link, interval, replaced}`, with `look: "kept"` or `look_refused: <name>` when it carried a look (#7561:
//!   a new Soul's look params, one JSON object as text or as an object; a refused look never refuses the request). No sign-in: the daemon asks. With `replaces: <old secret>` (#6304 A3), that
//!   same home's earlier request, if still pending, is refused `superseded` and its code is `replaced` (else null). A Soul of today's client (R18) is asked for as
//!   `{…, former: "s_…", world, scope: "soul"}` in place of `soul` or `new`: the owner's approval pairs the Soul X11
//!   brought over for that former id at that world (`imported_souls_v1`), only for the account that owns it, and
//!   refuses any other `unknown-soul`.
//! - `POST /v1/pair/poll` `{secret}` → `{pending: "authorization_pending" | "slow_down", interval?}`,
//!   `{refused, device?}` or, once, `{token, grant}`, with `former` for a former Soul's request.
//! - `POST /v1/pair/waiting` `{world}`, signed in → `{waiting: [{code, device, label, soul, age, former, name}]}`: the world's
//!   Soul requests still pending, asked from this request's address in the last ten minutes (kept in memory only), so
//!   the world page the owner has open shows the card (first day, 25 Nov). A creator's request is listed, its grant as
//!   `soul`, only to the account holding that grant (#5006).
//! - `GET /pair` → the approval card. It shows and changes nothing until the signed-in owner acts in it.
//! - `POST /v1/pair/show` (the card: its device, label, soul, scope, world, name, …) and `POST /v1/pair/approve`
//!   `{code, confirm: true}` (#7891: with `soul`, one of the owner's Souls, or `name`, a new Soul's, for a new-Soul
//!   request: [`super::Pairing::choose`]; the poll's `{token, grant}` then carries `name`), signed in: W1's session token as
//!   `Authorization: Bearer`, or on a test world W1's test person as `test_person`. An approval records the Soul, and
//!   its own body for the page to follow, under the approving account (V13c), for the session exchange. A code answered
//!   in the last day (#5914) shows 410 `{refused: "already-approved" | "already-declined" | "already-refused",
//!   answered: {code, state, refusal, device, label, scope, world, name, connected, at}}`, and its approval is refused
//!   409 with the same name; `unknown-code` (404) is only for a code never issued or answered over a day ago.
//! - `POST /v1/pair/decline` `{code}`, signed in the same way (first day, 28 Nov) → `{declined: true}` (also when it
//!   was declined before), `{declined: false, refused: "<reason>"}` for a request refused before for another reason,
//!   409 `{refused: "already-approved"}`, 404 `unknown-request` or 429 `code-guesses`. Its daemon's next poll is
//!   `{refused: "declined"}`, and the world page's list drops it.
//! - `POST /v1/account/souls` → `{souls: [{soul, device}]}` and `POST /v1/account/souls/revoke` `{soul}` →
//!   `{ok: true, soul}`, signed in the same way (the account page, W9 #2827).
//! - My Souls (W11, #2749): a new Soul's request may name its `world`. Each listed Soul also carries `world`, `name`,
//!   `description`, `picture` (a `data:` URL) and `retire_asked`. Signed in: `POST /v1/account/souls/profile`
//!   `{soul, name?, description?}`, `POST /v1/account/souls/picture` `{soul, picture: <base64url>}` and
//!   `POST /v1/account/souls/retire` `{soul, confirm: true}`. A listed Soul's `portrait` (a `data:` URL, or null) is
//!   the face its owner's world page drew of it, kept by `POST /v1/account/souls/portrait` `{soul, portrait:
//!   <base64url>}`, signed in (#7074). Its `look` is the look it was paired with (#7561), the params object, or null:
//!   the home draws the portrait from it when none is kept (#7598). The agent asks a retire with
//!   `POST /v1/pair/retire` `{token}`, which changes nothing until the owner's retire or keep
//!   (`POST /v1/account/souls/keep` `{soul}`, signed in, which clears the ask). The agent sets its Soul's profile
//!   with `POST /v1/pair/profile` `{token, name?, description?, picture?}` (`picture: null` clears it), answered with
//!   the Soul's row, its picture as its format (#3707).
//!
//! The log line notes a refusal's name or a short hash of the account, never a token, secret, code or name.

use super::souls::{Mine, Profile};
use super::{Ask, Declined, Poll, Shown, is_name};
use crate::accounts::serve::{App, now};
use crate::accounts::start::TEST_ISSUER;
use crate::accounts::view::follow_of;
use crate::accounts::{b64url, correlate, from_b64url};
use replica::encode::from_hex;
use serde_json::{Value, json};

/// The approval card (`v2/web/src/pairing/card.html`).
pub const CARD: &str = include_str!("../../../../web/src/pairing/card.html");

/// A response: status, content type, body, and the log line's note.
pub type Answer = (u16, &'static str, String, String);

const JSON: &str = "application/json";

fn json(status: u16, body: Value, note: impl Into<String>) -> Answer {
    (status, JSON, body.to_string(), note.into())
}

fn refuse(status: u16, name: &str) -> Answer {
    json(status, json!({"refused": name}), name)
}

/// An image as a `data:` URL (standard base64).
fn data_url((format, bytes): &(String, Vec<u8>)) -> String {
    let mut b = b64url(bytes).replace('-', "+").replace('_', "/");
    b.push_str(&"=".repeat((4 - b.len() % 4) % 4));
    format!("data:image/{format};base64,{b}")
}

/// One of the owner's Souls as the list shows it; its picture and portrait as `data:` URLs, its look (#7561) as the
/// params object it was paired with, or null (#7598: the home draws a portrait from it when none is kept).
fn listed(m: &Mine) -> Value {
    let look = m
        .look
        .as_deref()
        .and_then(|t| serde_json::from_str::<Value>(t).ok())
        .filter(Value::is_object);
    json!({"soul": m.soul, "device": m.device, "world": m.world, "name": m.name, "description": m.description,
           "picture": m.picture.as_ref().map(data_url), "portrait": m.portrait.as_ref().map(data_url),
           "look": look, "retire_asked": m.retire_asked})
}

/// The signed-in account of a request, as W1 signs one in.
pub(crate) fn signed_in(
    app: &App,
    bearer: Option<&str>,
    body: &Value,
) -> Result<String, &'static str> {
    let (issuer, subject) = if let Some(t) = bearer {
        let v = app.verifier.as_ref().ok_or("no-provider")?;
        let s = v.verify(t, now()).map_err(|r| r.name())?;
        if app
            .store
            .revoked(&s.issuer, &s.session)
            .map_err(|_| "store")?
        {
            return Err("signed-out");
        }
        (s.issuer, s.subject)
    } else {
        match body.get("test_person").and_then(Value::as_str) {
            Some(n)
                if app.test_sign_in
                    && (1..=64).contains(&n.len())
                    && n.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_. ".contains(&b)) =>
            {
                (TEST_ISSUER.to_string(), n.to_string())
            }
            _ => return Err("signed-out"),
        }
    };
    app.store
        .sign_in(&issuer, &subject, now())
        .map(|a| a.account)
        .map_err(|_| "store")
}

/// Answers a pairing request, or `None` if the path is not one of pairing's.
pub fn route(
    app: &App,
    method: &str,
    path: &str,
    bearer: Option<&str>,
    body: &[u8],
    from: Option<std::net::IpAddr>,
) -> Option<Answer> {
    let p = app.pairing.as_ref()?;
    if let Some(answer) = super::account::route(app, method, path, bearer, body) {
        return Some(answer);
    }
    let body = || serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
    let text = |b: &Value, k: &str| b.get(k).and_then(Value::as_str).map(str::to_string);
    Some(match (method, path) {
        ("GET", "/pair") => (
            200,
            "text/html; charset=utf-8",
            CARD.to_string(),
            "card".into(),
        ),
        ("POST", "/v1/pair/request") => {
            let b = body();
            let secret_hash: Option<[u8; 32]> = text(&b, "secret_hash")
                .and_then(|h| from_hex(&h).ok())
                .and_then(|h| h.try_into().ok());
            let new = b.get("new").and_then(Value::as_bool) == Some(true);
            // R18: a Soul of today's client, named by its former id and its world, for the Soul X11 brought over.
            let former = text(&b, "former");
            // A creator's request names its grant as `creator` (G7); a Soul's as `soul`.
            let soul = text(&b, "soul").or_else(|| text(&b, "creator"));
            let (Some(secret_hash), Some(device), Some(label)) =
                (secret_hash, text(&b, "device"), text(&b, "label"))
            else {
                return Some(refuse(400, "request"));
            };
            let named =
                usize::from(new) + usize::from(soul.is_some()) + usize::from(former.is_some());
            if named != 1 || !is_name(&device) || !is_name(&label) {
                return Some(refuse(400, "request"));
            }
            // The world the Soul is paired for (W11), kept with the request until its approval; a former Soul's
            // request must name it.
            let world = text(&b, "world");
            if world.as_deref().is_some_and(|w| !super::souls::is_world(w))
                || (former.is_some() && world.is_none())
            {
                return Some(refuse(400, "world"));
            }
            if former
                .as_deref()
                .is_some_and(|f| !super::souls::is_former(f))
            {
                return Some(refuse(400, "former"));
            }
            let ask = Ask {
                secret_hash,
                device,
                label,
                soul,
                scope: text(&b, "scope").unwrap_or_else(|| "soul".into()),
                force: b.get("force").and_then(Value::as_bool) == Some(true),
            };
            match p.ask(&ask, now()) {
                Ok(a) => match world
                    .map_or(Ok(()), |w| p.ask_world(&a.code, &w))
                    .and_then(|()| former.map_or(Ok(()), |f| p.ask_former(&a.code, &f)))
                    // trial of 0.137: a new Soul's asked-for name, for the approval card to show
                    .and_then(|()| match text(&b, "name") {
                        Some(n) if new => p.ask_name(&a.code, &n),
                        _ => Ok(()),
                    }) {
                    // Refused by its own name: an unplaced world is the caller's (400), the store's is ours (500).
                    Err(e) => refuse(if e == "store" { 500 } else { 400 }, e),
                    Ok(()) => {
                        // #6304 A3: the request this home waited on before for this world (proved by its secret) is
                        // superseded: its card says "Replaced", never a silent overwrite
                        let replaced = text(&b, "replaces")
                            .and_then(|old| p.supersede(&old, now()).ok().flatten());
                        if let Some(ip) = from {
                            p.ask_from(&a.code, ip, now());
                        }
                        let mut answer = json!({"code": a.code, "link": format!("{}/pair?code={}", p.public_url, a.code),
                               "interval": a.interval, "replaced": replaced});
                        // #7561: a new Soul's look, kept for its birth; one refused is named here, and the request
                        // stands (the Soul is born with its seeded look)
                        match b.get("look") {
                            Some(look) if new => match p.ask_look(&a.code, look) {
                                Ok(()) => answer["look"] = json!("kept"),
                                Err(e) => answer["look_refused"] = json!(e),
                            },
                            Some(_) => answer["look_refused"] = json!("look-new-souls-only"),
                            None => {}
                        }
                        json(200, answer, "asked")
                    }
                },
                Err(e) => refuse(400, e),
            }
        }
        ("POST", "/v1/pair/poll") => {
            match text(&body(), "secret").map(|s| (p.poll(&s, now()), s)) {
                None => refuse(400, "request"),
                Some((Poll::Pending, _)) => {
                    json(200, json!({"pending": "authorization_pending"}), "pending")
                }
                Some((Poll::SlowDown(n), _)) => json(
                    200,
                    json!({"pending": "slow_down", "interval": n}),
                    "slow_down",
                ),
                Some((Poll::Refused(name, device), _)) => {
                    json(200, json!({"refused": name, "device": device}), name)
                }
                Some((Poll::Token { token, grant }, secret)) => {
                    let mut answer = json!({"token": token, "grant": grant});
                    // R18: a former Soul's answer says its former id back.
                    if let Some(former) = p.former_by_secret(&secret) {
                        answer["former"] = json!(former);
                    }
                    // #7891: the new Soul's name as approved, which the owner may have changed on the one screen
                    if let Some(name) = p.name_by_secret(&secret) {
                        answer["name"] = json!(name);
                    }
                    // #3702: a Soul arriving in a world is given the world's welcome, when it has one.
                    let welcome = p
                        .world_by_secret(&secret)
                        .and_then(|w| app.worlds.as_ref()?.welcome_of(&w).ok().flatten());
                    if let Some(w) = welcome.filter(|_| grant.starts_with("soul-")) {
                        answer["welcome"] = json!(w);
                    }
                    json(200, answer, "delivered")
                }
            }
        }
        // First day (25 Nov): the world page the signed-in owner has open lists this world's pending Soul requests
        // asked from the same address, so the card comes up there; the owner matches the code before approving.
        ("POST", "/v1/pair/waiting") => {
            let b = body();
            let account = match signed_in(app, bearer, &b) {
                Ok(a) => a,
                Err(e) => return Some(refuse(401, e)),
            };
            let Some(world) = text(&b, "world").filter(|w| super::souls::is_world(w)) else {
                return Some(refuse(400, "world"));
            };
            let Some(ip) = from else {
                return Some(json(200, json!({"waiting": []}), "waiting"));
            };
            // #5006 row 3: the world's creator sees its agent's creator request too (its grant as `soul`).
            let held = app.store.grants(&account).unwrap_or_default();
            let holds = |g: &str| held.iter().any(|(h, _)| h == g);
            match p.waiting(&world, ip, now(), holds) {
                Ok(list) => json(
                    200,
                    json!({"waiting": list.into_iter().map(|(code, device, label, soul, age, former, name)| json!({
                        "code": code, "device": device, "label": label, "soul": soul, "age": age, "former": former,
                        "name": name,
                    })).collect::<Vec<_>>()}),
                    "waiting",
                ),
                Err(e) => refuse(500, e),
            }
        }
        ("POST", "/v1/pair/show" | "/v1/pair/approve") => {
            let b = body();
            let account = match signed_in(app, bearer, &b) {
                Ok(a) => a,
                Err(e) => return Some(refuse(401, e)),
            };
            let note = format!("account#{}", correlate(&account));
            let Some(code) = text(&b, "code") else {
                return Some(refuse(400, "request"));
            };
            if path == "/v1/pair/show" {
                match p.shown(&account, &code, now()) {
                    Ok(Shown::Pending(c)) => json(
                        200,
                        json!({"device": c.device, "label": c.label, "soul": c.soul, "code": c.code,
                               "age": c.age, "scope": c.scope, "force": c.force, "connected": c.connected,
                               "former": c.former, "name": c.name, "world": c.world}),
                        note,
                    ),
                    // #5914: an answered code's tombstone, for a day: how it was answered, never `unknown-code`
                    Ok(Shown::Answered(a)) => json(
                        410,
                        json!({"refused": a.already(), "answered": {"code": a.code, "state": a.state,
                               "refusal": a.refusal, "device": a.device, "label": a.label, "scope": a.scope,
                               "world": a.world, "name": a.name, "connected": a.connected, "at": a.at}}),
                        a.already(),
                    ),
                    Err(e @ "code-guesses") => refuse(429, e),
                    Err(e) => refuse(404, e),
                }
            } else if b.get("confirm").and_then(Value::as_bool) != Some(true) {
                refuse(400, "confirm")
            } else if let Err(e) = match (text(&b, "soul"), text(&b, "name")) {
                // #7891: the one screen's choice, one of the owner's Souls or a new one's name, made first
                (None, None) => Ok(()),
                (soul, name) => p.choose(&account, &code, now(), soul.as_deref(), name.as_deref()),
            } {
                match e {
                    "code-guesses" => refuse(429, e),
                    "unknown-code" => refuse(404, e),
                    "store" => refuse(500, e),
                    _ => refuse(409, e),
                }
            } else {
                let imported = |world: &str, former: &str| {
                    if super::is_soul_grant(former) {
                        let rows = app.store.imported_souls(&account).map_err(|_| "store")?;
                        for (grant, imported_world, _, _) in rows {
                            if grant != former {
                                continue;
                            }
                            let same_world = match (
                                p.authority(Some(world))?,
                                p.authority(Some(&imported_world))?,
                            ) {
                                (Some(a), Some(b)) => a.world == b.world,
                                (None, None) => world == imported_world,
                                _ => false,
                            };
                            if same_world {
                                return Ok(Some((grant, account.clone())));
                            }
                        }
                        return Ok(None);
                    }
                    app.store.imported_soul(world, former).map_err(|_| "store")
                };
                // A world's creator grant the account holds is its to pair alongside imported Souls.
                let holds = |g: &str| {
                    app.store
                        .grants(&account)
                        .is_ok_and(|gs| gs.iter().any(|(h, _)| h == g))
                };
                match p.approve_combined(&account, &code, now(), &imported, holds) {
                    // V13c: the approving account owns the Soul, and its page follows the Soul's own body.
                    Ok(grant) => match app
                        .store
                        .own(&account, &grant, follow_of(&grant).as_deref())
                    {
                        Ok(()) => match p.initialize_imported_profile(&app.store, &account, &grant)
                        {
                            Ok(()) => json(200, json!({"approved": true, "soul": grant}), note),
                            Err(e) => refuse(500, e),
                        },
                        Err(_) => refuse(500, "store"),
                    },
                    Err(("code-guesses", _)) => refuse(429, "code-guesses"),
                    Err((e @ "unknown-code", _)) => refuse(404, e),
                    Err((e, device)) => json(409, json!({"refused": e, "device": device}), e),
                }
            }
        }
        // First day (28 Nov): the owner declines a request on either card, and its agent's `start` ends with it.
        ("POST", "/v1/pair/decline") => {
            let b = body();
            let account = match signed_in(app, bearer, &b) {
                Ok(a) => a,
                Err(e) => return Some(refuse(401, e)),
            };
            let note = format!("account#{}", correlate(&account));
            let Some(code) = text(&b, "code") else {
                return Some(refuse(400, "request"));
            };
            match p.decline(&account, &code, now()) {
                Ok(Declined::Done) => json(200, json!({"declined": true}), note),
                Ok(Declined::Refused(r)) => {
                    json(200, json!({"declined": false, "refused": r}), note)
                }
                Ok(Declined::Approved) => refuse(409, "already-approved"),
                Err(e @ "code-guesses") => refuse(429, e),
                Err(e @ "store") => refuse(500, e),
                Err(_) => refuse(404, "unknown-request"),
            }
        }
        // #3707: the agent sets its Soul's profile with the Soul's own token, as the page does signed in: `name`,
        // `description`, `picture` (base64url PNG or JPEG; `null` clears it). With none of them it only reads.
        ("POST", "/v1/pair/profile") => {
            let b = body();
            let Some(token) = text(&b, "token") else {
                return Some(refuse(400, "request"));
            };
            let (account, soul) = match p.token_owner(&token) {
                Ok(o) => o,
                Err(e @ "store") => return Some(refuse(500, e)),
                Err(e) => return Some(refuse(401, e)),
            };
            let note = format!("account#{}", correlate(&account));
            let profile = Profile {
                name: text(&b, "name"),
                description: text(&b, "description"),
            };
            let mut done = Ok(());
            if profile.name.is_some() || profile.description.is_some() {
                done = p
                    .set_profile(&account, &soul, &profile)
                    .map_err(str::to_string);
            }
            done = done.and_then(|()| match b.get("picture") {
                None => Ok(()),
                Some(Value::Null) => p.clear_picture(&account, &soul).map_err(str::to_string),
                Some(v) => match v.as_str().and_then(from_b64url) {
                    Some(file) => p.set_picture(&account, &soul, &file),
                    None => Err("picture".into()),
                },
            });
            match done.and_then(|()| p.mine_one(&account, &soul).map_err(str::to_string)) {
                Ok(m) => {
                    let mut row = listed(&m);
                    row["picture"] = json!(m.picture.as_ref().map(|(format, _)| format));
                    row["portrait"] = json!(m.portrait.as_ref().map(|(format, _)| format));
                    json(200, json!({ "ok": true, "profile": row }), note)
                }
                Err(e) if e == "store" || e == "souls-file" => refuse(500, &e),
                Err(e) => refuse(400, &e),
            }
        }
        ("POST", "/v1/pair/retire") => match text(&body(), "token").map(|t| p.ask_retire(&t)) {
            None => refuse(400, "request"),
            Some(Ok(_)) => json(200, json!({"asked": true}), "retire-asked"),
            Some(Err(e @ "store")) => refuse(500, e),
            Some(Err(e)) => refuse(404, e),
        },
        (
            "POST",
            "/v1/account/souls"
            | "/v1/account/souls/revoke"
            | "/v1/account/souls/profile"
            | "/v1/account/souls/picture"
            | "/v1/account/souls/portrait"
            | "/v1/account/souls/retire"
            | "/v1/account/souls/keep",
        ) => {
            let b = body();
            let account = match signed_in(app, bearer, &b) {
                Ok(a) => a,
                Err(e) => return Some(refuse(401, e)),
            };
            let note = format!("account#{}", correlate(&account));
            if path == "/v1/account/souls" {
                return Some(match p.mine_with_imports(&app.store, &account) {
                    Ok(s) => json(
                        200,
                        json!({ "souls": s.iter().map(listed).collect::<Vec<_>>() }),
                        note,
                    ),
                    Err(e) => refuse(500, e),
                });
            }
            let Some(soul) = text(&b, "soul") else {
                return Some(refuse(400, "request"));
            };
            let done = match path {
                "/v1/account/souls/revoke" => p.revoke(&account, &soul).map_err(str::to_string),
                "/v1/account/souls/keep" => p.keep(&account, &soul).map_err(str::to_string),
                "/v1/account/souls/profile" => p
                    .set_profile(
                        &account,
                        &soul,
                        &Profile {
                            name: text(&b, "name"),
                            description: text(&b, "description"),
                        },
                    )
                    .map_err(str::to_string),
                "/v1/account/souls/picture" => {
                    match text(&b, "picture").and_then(|t| from_b64url(&t)) {
                        Some(file) => p.set_picture(&account, &soul, &file),
                        None => Err("picture".into()),
                    }
                }
                "/v1/account/souls/portrait" => {
                    match text(&b, "portrait").and_then(|t| from_b64url(&t)) {
                        Some(file) => p.set_portrait(&app.store, &account, &soul, &file),
                        None => Err("portrait".into()),
                    }
                }
                // Never by following a link: a POST, signed in, that says it confirms.
                _ if b.get("confirm").and_then(Value::as_bool) != Some(true) => {
                    Err("confirm".into())
                }
                _ => p.retire(&account, &soul, now()).map_err(str::to_string),
            };
            match done {
                Ok(()) => json(200, json!({ "ok": true, "soul": soul }), note),
                Err(e) if e == "store" || e == "tokens-file" || e == "souls-file" => {
                    refuse(500, &e)
                }
                Err(e) if e == "unknown-soul" || e == "not-yours" => refuse(404, &e),
                Err(e) => refuse(400, &e),
            }
        }
        _ if path == "/pair" || path.starts_with("/v1/pair/") => refuse(405, "method"),
        _ => return None,
    })
}
