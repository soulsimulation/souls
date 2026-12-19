//! A body's path read against solids (#8412), for the tests that print what a walk met: every sample is asked of
//! `sim::links::swept` three ways, at the body's centre, at a standard body's radius and at that radius with the
//! clearance floors are cut with.

use replica::pose::Vec3;
use sim::ground::scene::Solid;
use sim::links::swept::{clear, met};
use std::collections::BTreeMap;

/// The centre: a millimetre about it, µm.
pub const CENTRE: i64 = 1_000;
/// A standard body's radius, µm.
pub const BODY: i64 = sim::ground::HUMAN_RADIUS * 1000;
/// A standard body's radius and the clearance kept beyond it, µm.
pub const ROOM: i64 = (sim::ground::HUMAN_RADIUS + sim::ground::MARGIN) * 1000;

/// One solid's meetings: samples met at the centre, by the body, and within its clearance; the first and last.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub centre: usize,
    pub body: usize,
    pub room: usize,
    pub first: Vec3,
    pub last: Vec3,
}

#[derive(Default)]
pub struct Tally {
    pub by: BTreeMap<usize, Hit>,
    pub samples: usize,
}

fn mm(p: Vec3) -> [i64; 3] {
    [p.x / 1000, p.y / 1000, p.z / 1000]
}

impl Tally {
    /// A body standing with its feet at `p` (the solids' frame, µm).
    pub fn add(&mut self, solids: &[Solid], p: Vec3) {
        self.samples += 1;
        for m in met(&[p], solids, ROOM) {
            let one = &solids[m.solid..=m.solid];
            let e = self.by.entry(m.solid).or_insert(Hit {
                centre: 0,
                body: 0,
                room: 0,
                first: p,
                last: p,
            });
            e.room += 1;
            e.body += usize::from(!clear(&[p], one, BODY));
            e.centre += usize::from(!clear(&[p], one, CENTRE));
            e.last = p;
        }
    }

    /// The samples a body's centre was inside a solid, over all solids.
    pub fn centre(&self) -> usize {
        self.by.values().map(|h| h.centre).sum()
    }

    pub fn print(&self, names: &[String], solids: &[Solid], unit: &str) {
        if self.by.is_empty() {
            println!("    clear over {} {unit}", self.samples);
        }
        for (k, h) in &self.by {
            let s = &solids[*k];
            let lo = s
                .ring
                .iter()
                .fold([i64::MAX; 2], |m, c| [m[0].min(c[0]), m[1].min(c[1])]);
            let hi = s
                .ring
                .iter()
                .fold([i64::MIN; 2], |m, c| [m[0].max(c[0]), m[1].max(c[1])]);
            println!(
                "    solid {k} ({}; x {}..{}, z {}..{}, y {}..{} mm): centre inside {} {unit}, body {} , with clearance {} of {}; from {:?} to {:?}",
                names[*k],
                lo[0] / 1000,
                hi[0] / 1000,
                lo[1] / 1000,
                hi[1] / 1000,
                s.y0 / 1000,
                s.y1 / 1000,
                h.centre,
                h.body,
                h.room,
                self.samples,
                mm(h.first),
                mm(h.last)
            );
        }
    }
}

/// `line` sampled every 10 mm.
pub fn along(line: &[Vec3], solids: &[Solid]) -> Tally {
    let mut tally = Tally::default();
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = common_dist(a, b);
        let steps = (len / 10_000).max(1);
        for s in 0..=steps {
            tally.add(
                solids,
                Vec3::new(
                    a.x + (b.x - a.x) * s / steps,
                    a.y + (b.y - a.y) * s / steps,
                    a.z + (b.z - a.z) * s / steps,
                ),
            );
        }
    }
    tally
}

fn common_dist(a: Vec3, b: Vec3) -> i64 {
    super::dist(a, b)
}
