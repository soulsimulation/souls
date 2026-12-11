//! Complete an existing owned create from confirmed placement; never request a new placement or expire one.
use super::*;
use crate::host::Hosts;

pub(super) struct Placement {
    hosts: Hosts,
    placed: Option<PathBuf>,
}

/// Only `confirm` constructs this, after checking the assigned machine, immutable instance and founder.
struct Confirmed {
    name: String,
    instance: String,
    founder: String,
    machine: Option<String>,
    answer: Json,
}

impl Placement {
    pub(super) fn new(hosts: Hosts, placed: Option<PathBuf>) -> Self {
        Self { hosts, placed }
    }

    fn confirm(&self, row: &Json, owner: &handoff::Ownership) -> Option<Confirmed> {
        let name = row["name"].as_str()?;
        let machine = match row.get("machine") {
            None => None,
            Some(value) => Some(value.as_str()?),
        };
        let answer = self
            .hosts
            .call(
                machine,
                "status",
                &json!({
                    "name": name, "lineage": to_hex(&owner.lineage),
                }),
            )
            .ok()?;
        let instance = format!(
            "{}-{}",
            to_hex(&owner.lineage),
            principal_text(owner.zone).replace(':', "-")
        );
        let founder = principal_text(owner.founder);
        if answer["state"] != "placed"
            || answer["instance"] != instance
            || answer["creator"] != founder
        {
            return None;
        }
        Some(Confirmed {
            name: name.into(),
            instance,
            founder,
            machine: machine.map(str::to_owned),
            answer,
        })
    }

    fn publish(&self, confirmed: &Confirmed) -> R<()> {
        if let Some(machine) = confirmed
            .machine
            .as_deref()
            .filter(|m| *m != self.hosts.here)
        {
            let a = &confirmed.answer;
            self.hosts.call(None, "route", &json!({"name": confirmed.name, "machine": machine,
                "port": a["port"], "stream": a["route"]["stream"], "history": a["route"]["history"]
            })).or_else(|_| refuse("create-recovery-pending", "placement route publication is unavailable"))?;
        }
        if let Some(file) = &self.placed {
            crate::pairing::record_placed(
                file,
                &confirmed.name,
                &confirmed.instance,
                &confirmed.founder,
                confirmed.machine.as_deref(),
            )
            .or_else(|name| refuse(name, "placement authority publication is unavailable"))?;
        }
        Ok(())
    }
}

impl<S: Store> Worlds<S> {
    /// Called only after authentication. Unknown placement stays unchanged. The public list is still read-only.
    /// Ready rows participate too: startup or a failed account write may have completed only the first half.
    pub(super) fn recover_owned(&self, creator: Id) -> R<Vec<String>> {
        let Some(placement) = &self.recovery else {
            return Ok(Vec::new());
        };
        let (_, rows) = read_rows(&self.reads)?;
        let mut completed = Vec::new();
        for before in rows.into_iter().filter(|row| {
            row_creator(row) == Some(principal_text(creator).as_str())
                && row.get("template").and_then(Json::as_str) != Some(IMPORTED)
                && row.get(handoff::PENDING).is_none()
                && archive::active(row).is_ok()
        }) {
            let owner = handoff::ownership(&self.reads, &before)?;
            if owner.creator != Some(creator) {
                continue;
            }
            let Some(confirmed) = placement.confirm(&before, &owner) else {
                continue;
            };
            // No list lock spans the host's status read. The conditional write rechecks the whole authority basis
            // after that read, including a concurrent transfer/archive/move; unrelated settings are preserved.
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let (etag, rows) = read_rows(&inner.dir.store)?;
            let saved = write_rows(&inner.dir.store, etag, rows, |rows| {
                let row = rows
                    .iter_mut()
                    .find(|row| row["name"] == before["name"])
                    .ok_or_else(|| Refusal {
                        name: "create-recovery-changed",
                        detail: "world no longer listed".into(),
                    })?;
                if row.get("machine") != before.get("machine")
                    || row.get(archive::FIELD) != before.get(archive::FIELD)
                    || row.get(handoff::PENDING).is_some()
                    || archive::active(row).is_err()
                    || handoff::ownership(&inner.dir.store, row)? != owner
                {
                    return refuse(
                        "create-recovery-changed",
                        "world authority changed during placement confirmation",
                    );
                }
                row["ready"] = json!(true);
                Ok(())
            });
            let (saved, ()) = match saved {
                Err(e) if e.name == "create-recovery-changed" => continue,
                other => other?,
            };
            *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(saved);
            // The checked placement is published only after the CAS, while local ownership mutations are excluded.
            placement.publish(&confirmed)?;
            completed.push(confirmed.name);
        }
        Ok(completed)
    }
}
