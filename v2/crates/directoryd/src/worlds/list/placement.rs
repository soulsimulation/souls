//! Request-only handoff to the installed finite initializer. The directory never launches a world under its limit.
use super::{Start, Starter};
use crate::directory::store::{R, refuse};
use crate::host::{Hosts, RECORDS_FOR};
use replica::ids::{Hash, Purpose};
use serde_json::json;
use std::path::PathBuf;

pub(super) fn build_pin() -> R<Vec<u8>> {
    let configured = std::env::var_os("DIRECTORYD_PLACEMENT_CONFIG")
        .map(|path| {
            let bytes = std::fs::read(path)
                .or_else(|_| refuse("build-invalid", "placement configuration is unreadable"))?;
            let config: serde_json::Value = serde_json::from_slice(&bytes)
                .or_else(|_| refuse("build-invalid", "placement configuration is malformed"))?;
            config
                .get("build")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .ok_or_else(|| replica::effects::Refusal {
                    name: "build-invalid",
                    detail: "placement build is missing".into(),
                })
        })
        .transpose()?;
    match configured.or_else(|| std::env::var("WORLDD_BUILD").ok()) {
        Some(pin) => {
            let bytes = replica::encode::from_hex(&pin)
                .or_else(|_| refuse("build-invalid", "the installed build pin"))?;
            if bytes.len() != 34 || !bytes.starts_with(&[0x12, 0x20]) {
                return refuse("build-invalid", "the installed build pin");
            }
            Ok(bytes)
        }
        None => Ok(Hash::of(Purpose::Fixture, b"souls/worldd/0.0.0").to_bytes()),
    }
}

/// The starter over the host agents (#6591): the placement of the world's machine is asked for (`request`) and asked
/// whether it placed the world (`status`); the directory touches no placement folder. The request carries the
/// create's records ([`Start::records`], #7105), so no machine's placement reads the directory's store. A world placed is recorded in the
/// directory's own copy of the map of placed worlds (`placed`, [`crate::pairing::PLACED_ENV`]), with its machine, so its
/// Souls can pair, and a world on another machine gets its route on this one (#6540), so it is reached at the one address. A machine that does not answer refuses a create `start-failed` and leaves a probe not known.
pub(super) fn starter(hosts: Hosts, placed: Option<PathBuf>, clock: fn() -> u64) -> Starter {
    Box::new(move |s: &Start| {
        let lineage = replica::encode::to_hex(&s.lineage);
        let status = hosts.call(
            s.machine,
            "status",
            &json!({"name": s.name, "lineage": lineage}),
        );
        let record = |a: &serde_json::Value| -> R<()> {
            let (Some(instance), Some(creator)) = (a["instance"].as_str(), a["creator"].as_str())
            else {
                return refuse("start-failed", "a placement status names no instance");
            };
            // #6540: a world placed on another machine is reached at this one's address through its route here, which
            // this machine's host agent writes: that machine's name, its gateway's port, the paths its own route names.
            if let Some(machine) = s.machine.filter(|m| *m != hosts.here) {
                let route = json!({"name": s.name, "machine": machine, "port": a["port"],
                    "stream": a["route"]["stream"], "history": a["route"]["history"]});
                hosts
                    .call(None, "route", &route)
                    .or_else(|e| refuse("start-failed", format!("the world's route here: {e}")))?;
            }
            match &placed {
                Some(file) => {
                    crate::pairing::record_placed(file, s.name, instance, creator, s.machine)
                        .or_else(|e| refuse("start-failed", e))
                }
                None => Ok(()),
            }
        };
        if s.probe {
            // Rule 10: placed, not placed, or not known (a placement written but not ready, or no answer).
            return match status {
                Ok(a) if a["state"] == "placed" => record(&a),
                Ok(a) if a["state"] == "none" => {
                    refuse("world-starting", "no placement of this world finished")
                }
                Ok(_) => refuse(
                    "start-failed",
                    "a placement of this world may still be running",
                ),
                Err(e) => refuse("start-failed", format!("the world's machine: {e}")),
            };
        }
        if let Ok(a) = &status
            && a["state"] == "placed"
        {
            if a["request"] != s.request
                || a["creator"] != crate::accounts::principal_text(s.creator)
            {
                return refuse(
                    "start-failed",
                    "placement status does not match this request",
                );
            }
            return record(a);
        }
        // How long the records hold, from the call, on the agent's clock (#7105): RECORDS_FOR, or less so that the
        // placement's re-read after its status still ends RECORDS_FOR (more than the call's own time) before rule 10
        // may end the create. Read now, as the request is sent, not when the click came.
        let for_s = s.place_by.map_or(RECORDS_FOR, |by| {
            by.saturating_sub(clock().saturating_add(RECORDS_FOR))
                .min(RECORDS_FOR)
        });
        let Some(records) = s.records.filter(|_| for_s > 0) else {
            return refuse(
                "world-starting",
                "too near the create's end for its machine to place it; no placement asked",
            );
        };
        hosts
            .call(
                s.machine,
                "request",
                &json!({"request": s.request, "create": records, "for_s": for_s}),
            )
            .or_else(|e| {
                refuse(
                    "start-failed",
                    format!("placement initializer is unavailable: {e}"),
                )
            })?;
        refuse(
            "world-starting",
            "this owned request is awaiting placement; retry the same click",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use replica::ids::{Id, Scope};

    #[test]
    fn rule10_a_probe_asks_the_worlds_machine_by_name_and_lineage_and_records_what_it_placed() {
        let root = std::env::temp_dir().join(format!(
            "souls-probe-{}",
            replica::encode::to_hex(&crate::accounts::random::<8>())
        ));
        std::fs::create_dir_all(&root).unwrap();
        let (hosts, stand_in) =
            crate::host::stand_in::hosts(&[("m1", &root, false), ("m2", &root, true)]);
        let placed = root.join("placed.json");
        // The directory's clock when each request is sent: 1,000 s.
        let start = starter(hosts, Some(placed.clone()), || 1000);
        let creator = Id::new(Scope([1; 16]), 0).unwrap();
        let records =
            json!({"intent": {"request": "a".repeat(64)}, "name": "a1", "row": {"name": "lab"}});
        let ask_by = |name: &str, probe: bool, records: Option<&serde_json::Value>, place_by| {
            start(&Start {
                name,
                template: std::path::Path::new(""),
                lineage: [0x11; 16],
                creator,
                claim: None,
                request: &"a".repeat(64),
                probe,
                machine: Some("m2"),
                records,
                place_by,
            })
            .map_err(|e| e.name)
        };
        let ask_with = |name: &str, probe: bool, records| ask_by(name, probe, records, None);
        let ask = |name: &str, probe: bool| ask_with(name, probe, (!probe).then_some(&records));
        let lineage = replica::encode::to_hex(&[0x11; 16]);
        assert_eq!(ask("lab", true), Err("world-starting"), "never placed");
        assert_eq!(
            ask_with("lab", false, None),
            Err("world-starting"),
            "no records: nothing asked"
        );
        // Rule 10 may end it at 1,060: sent at 1,000 (the send's clock, not the click's), its records could hold
        // nothing, since their re-read must end RECORDS_FOR before it.
        assert_eq!(
            ask_by("lab", false, Some(&records), Some(1000 + RECORDS_FOR)),
            Err("world-starting"),
            "too near rule 10's end when sent: nothing asked"
        );
        assert!(stand_in.requests.lock().unwrap().is_empty());
        assert_eq!(
            ask_by("lab", false, Some(&records), Some(1000 + RECORDS_FOR + 15)),
            Err("world-starting"),
            "asked, the records holding 15 s"
        );
        assert_eq!(
            stand_in
                .bodies
                .lock()
                .unwrap()
                .pop()
                .map(|b| b["for_s"].clone()),
            Some(json!(15))
        );
        stand_in.requests.lock().unwrap().clear();
        stand_in.records.lock().unwrap().clear();
        assert_eq!(ask("lab", false), Err("world-starting"), "asked for");
        assert_eq!(
            stand_in
                .bodies
                .lock()
                .unwrap()
                .last()
                .map(|b| b["for_s"].clone()),
            Some(json!(RECORDS_FOR)),
            "far from rule 10's end (or a create it never ends): the whole bound"
        );
        assert_eq!(
            *stand_in.requests.lock().unwrap(),
            [("m2".to_owned(), "a".repeat(64))]
        );
        // #7105: the request carries what the machine places the world from; it reads no store of its own.
        assert_eq!(
            *stand_in.records.lock().unwrap(),
            std::slice::from_ref(&records)
        );
        let instance = format!("{lineage}-{}-0", "01".repeat(16));
        let founder = crate::accounts::principal_text(creator);
        stand_in.place("m2", "lab", &lineage, &"a".repeat(64), &instance, &founder);
        assert_eq!(ask("lab", false), Ok(()));
        assert_eq!(ask("lab", true), Ok(()));
        let map: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&placed).unwrap()).unwrap();
        assert_eq!(
            map["worlds"]["lab"],
            json!({"instance": instance, "creator": founder, "machine": "m2"})
        );
        stand_in.stopped.lock().unwrap().insert("m2".into());
        assert_eq!(
            ask("lab", true),
            Err("start-failed"),
            "a machine that does not answer is not known"
        );
        assert_eq!(ask("lab-2", false), Err("start-failed"));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
