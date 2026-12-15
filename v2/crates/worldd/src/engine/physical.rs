//! Physical entries shared by the live engine, edit checker and restart.
use super::*;
use replica::edit::Refused;

/// One physical reading of the boot entries and the creator's canonical definitions.
/// The entry readers use plain names. Admission still uses each exact full kind.
#[derive(Clone)]
pub struct Physical {
    pub entries: Arc<Json>,
    pub structure: Arc<sim::structure::Structure>,
    // All defined names, including dormant plans. True if their revisions agree.
    defined: BTreeMap<String, bool>,
}

impl Physical {
    /// Writer and map projection need exactly the same names at startup.
    pub fn install(&self, tree: &Tree, rules: &mut Rules) -> R<()> {
        self.consistent().map_err(|e| refusal(e.name, e.detail))?;
        for (name, kind) in replica::kinds::defined::kinds_in(tree) {
            if self.entries.get(plain(&name)).is_some() {
                rules.kinds.entry(name).or_insert(kind);
            }
        }
        Ok(())
    }

    pub fn current(boot: &Arc<Json>, tree: &Tree) -> Self {
        Self::read(boot, crate::activity_kinds::revisions(tree))
    }

    fn read(boot: &Arc<Json>, mut records: Vec<(String, Json)>) -> Self {
        // Read all typed slots to discover implicit plans. An ordinary holder's
        // geometry must still be looked up by its exact revision.
        records.retain(|(k, _)| boot.get(k).is_none());
        let mut all = boot.obj().unwrap_or_default().to_vec();
        all.extend(records.iter().cloned().collect::<BTreeMap<_, _>>());
        let mut entries = Json::Obj(all);
        let structure = Arc::new(sim::structure::Structure::from_entries(&entries));
        let mut defined = BTreeMap::new();
        let mut physical = BTreeSet::new();
        for (k, e) in records {
            let current = entries.get(&k).unwrap();
            *defined.entry(k.clone()).or_insert(true) &= Self::compatible(&e, current);
            if Self::physical(&e, &structure) {
                physical.insert(k);
            }
        }
        if let Json::Obj(rows) = &mut entries {
            rows.retain(|(k, _)| {
                !defined.contains_key(k) || physical.contains(k) || structure.is_assembly(k)
            });
        }
        Self {
            structure,
            entries: Arc::new(entries),
            defined,
        }
    }

    fn admits(place: &Json) -> impl Iterator<Item = &str> {
        let kinds = place.get("kinds");
        let one = place.get("admits").filter(|_| kinds.is_none());
        kinds
            .and_then(Json::arr)
            .unwrap_or_default()
            .iter()
            .chain(one)
            .filter_map(Json::str)
    }

    fn physical(e: &Json, structure: &sim::structure::Structure) -> bool {
        let rows = |key| e.get(key).and_then(Json::obj).unwrap_or_default();
        let has = |k, field| e.get(k).and_then(|v| v.get(field)).is_some();
        let admits = || rows("slots").iter().flat_map(|(_, s)| Self::admits(s));
        sim::activity::carry::states_load(e)
            || (admits().any(|k| structure.stands(k)) && admits().any(|k| structure.bears(k)))
            || has("geometry", "held_mm")
            || has("state", "raise_crew")
            || rows("points")
                .iter()
                .any(|(_, p)| p.get("role").and_then(Json::str) == Some("joint"))
            || rows("slots").iter().any(|(_, s)| s.get("joins").is_some())
    }

    /// Changes to labels, cards, role programs and unrelated fields need no new physical reading.
    fn compatible(a: &Json, b: &Json) -> bool {
        let links = |e: &Json| {
            let rows = e.get("links").and_then(Json::obj).unwrap_or_default();
            rows.iter()
                .filter(|(_, v)| {
                    v.get("from")
                        .and_then(Json::str)
                        .is_some_and(|s| s.contains(':'))
                })
                .cloned()
                .collect::<Vec<_>>()
        };
        let state = |e: &Json, k: &str| e.get("state").and_then(|s| s.get(k)).cloned();
        ["geometry", "points", "slots", "children", "motion"]
            .iter()
            .all(|k| a.get(k) == b.get(k))
            && links(a) == links(b)
            && [
                "hold_crew",
                "carry_crew",
                "raise_crew",
                "brace_levels",
                "symmetry",
                "member_steps",
                "member_stand_mm",
                "member_across_mm",
                "member_raise_foot_mm",
            ]
            .iter()
            .all(|k| state(a, k) == state(b, k))
    }

    /// Every declared join has a destination and a readable pair. Point names are optional.
    fn validate(&self, name: &str, e: &Json) -> Result<(), String> {
        let one = Json::Obj(vec![(name.to_owned(), e.clone())]);
        if let Some(r) = Stated::read(&one).unread.get(name) {
            return Err(r.detail.clone());
        }
        let slots = e.get("slots");
        for (key, slot) in slots.and_then(Json::obj).unwrap_or_default() {
            let Some(joins) = slot.get("joins") else {
                continue;
            };
            let path = format!("{name}.slots.{key}.joins");
            for (i, j) in joins
                .arr()
                .ok_or_else(|| format!("{path} must be a list"))?
                .iter()
                .enumerate()
            {
                let at = format!("{path}[{i}]");
                let to = j
                    .get("to")
                    .and_then(Json::str)
                    .filter(|t| *t != key)
                    .ok_or_else(|| format!("{at}.to names another place"))?;
                let dest = slots
                    .and_then(|s| s.get(to))
                    .ok_or_else(|| format!("{at}.to unknown place {to}"))?;
                let connectors = |place: &Json, which: &str| {
                    let mut points = Vec::new();
                    for k in Self::admits(place) {
                        for (p, c) in self
                            .entries
                            .get(k)
                            .and_then(|e| e.get("points"))
                            .and_then(Json::obj)
                            .unwrap_or_default()
                        {
                            if j.get(which).is_none_or(|n| n.str() == Some(p))
                                && c.get("role").and_then(Json::str) == Some("joint")
                                && let (Some(conn), Some(mates)) = (
                                    c.get("connector").and_then(Json::str),
                                    c.get("mates").and_then(Json::str),
                                )
                            {
                                points.push((k.to_owned(), conn, mates));
                            }
                        }
                    }
                    points
                };
                let (a, b) = (connectors(slot, "own"), connectors(dest, "its"));
                if !self.structure.is_assembly(name)
                    || !a.iter().any(|(x, c, m)| {
                        b.iter().any(|(y, d, n)| {
                            c == n && d == m && self.structure.joint_type(x, y).is_some()
                        })
                    })
                {
                    return Err(format!("{at} has no admitted pair of joining kinds"));
                }
            }
        }
        Ok(())
    }

    fn consistent(&self) -> Result<(), Refused> {
        for (name, same) in &self.defined {
            if !same && self.entries.get(name).is_some() {
                return Err(Refused {
                    op: None,
                    name: "kind.invalid",
                    detail: format!("{name} has incompatible physical revisions"),
                });
            }
        }
        Ok(())
    }

    pub(crate) fn preserves(&self, old: &sim::structure::Structure) -> Result<(), Refused> {
        self.consistent()?;
        for name in old.kinds().0 {
            if (self.defined.contains_key(name) || self.entries.get(name).is_some())
                && !self.structure.preserves(old, name)
            {
                return Err(Refused {
                    op: None,
                    name: "kind.in-use",
                    detail: format!("a definition changes supports of {name}"),
                });
            }
        }
        Ok(())
    }

    /// Compile the prospective catalogue before placement geometry, including earlier definitions
    /// in this batch. Normal edit admission still checks their namespaces, hashes and ordering.
    pub(crate) fn after(
        &self,
        boot: &Arc<Json>,
        tree: &Tree,
        ops: &[replica::edit::Op],
    ) -> Result<Option<Self>, Refused> {
        use replica::{
            edit::{Op, Ref},
            kinds::defined,
        };
        let mut added = Vec::new();
        let mut removed = BTreeSet::new();
        for (i, op) in ops.iter().enumerate() {
            match op {
                Op::Place { kind, fields, .. } if defined::is_definition(kind.as_str()) => {
                    if let Some(Value::Bytes(b)) = fields.get(&defined::ENTRY)
                        && let Ok(d) = defined::read_new(b, &|_| false)
                    {
                        added.push((i, d));
                    }
                }
                Op::Remove {
                    node: Ref::New(name),
                } => {
                    added.retain(|(n, _)| !matches!(&ops[*n],Op::Place{name:k,..} if k==name));
                }
                Op::Remove {
                    node: Ref::Node(id),
                } if tree
                    .handle(*id)
                    .and_then(|h| tree.node(h))
                    .is_some_and(|n| defined::is_definition(n.kind().as_str())) =>
                {
                    removed.insert(*id);
                }
                _ => {}
            }
        }
        if added.is_empty() && removed.is_empty() {
            return Ok(None);
        }
        // Mirror the root's revision order. Keep the prior reading for comparisons
        // even when the same batch withdraws a definition before replacing it.
        let mut records = Vec::new();
        for (id, full, bytes) in defined::nodes(tree) {
            if !removed.contains(&id)
                && let Some(d) = defined::stored(&full, &bytes)
            {
                let k = plain(&full);
                records.push((k.to_owned(), d.entry.clone()));
            }
        }
        let mut revisions: BTreeMap<_, _> = crate::activity_kinds::definitions(tree)
            .into_iter()
            .collect();
        records.extend(
            added
                .iter()
                .map(|(_, d)| (plain(&d.full).to_owned(), d.entry.clone())),
        );
        let next = Self::read(boot, records);
        for (i, d) in &added {
            let k = plain(&d.full);
            if let Some(old) = revisions.insert(k.to_owned(), d.entry.clone())
                && (Self::physical(&old, &self.structure)
                    || Self::physical(&d.entry, &next.structure))
                && !Self::compatible(&old, &d.entry)
            {
                return Err(Refused {
                    op: Some(*i),
                    name: "kind.invalid",
                    detail: format!(
                        "operation {i}: {k} has another physical revision, use a distinct name"
                    ),
                });
            }
            next.validate(plain(&d.full), &d.entry)
                .map_err(|detail| Refused {
                    op: Some(*i),
                    name: "kind.invalid",
                    detail: format!("operation {i}: {detail}"),
                })?;
        }
        next.preserves(&self.structure)?;
        Ok(Some(next))
    }
}
