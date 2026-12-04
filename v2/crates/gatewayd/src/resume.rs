//! Resuming a stream from a cursor (Engine v2 I1, #2683). A client's cursor is the last version it applied, a T3
//! version `[lineage, zone, epoch, sequence]` (`v2/docs/ids.md` rule 8). For each grant the gateway keeps the last
//! [`KEPT`] frames the world sent it, each with its version. A client that signs in with a cursor gets every kept frame
//! after it, or is told by name ([`CANNOT_RESUME`]) that it cannot and must start again: when the cursor is from
//! another lineage or zone, from another epoch than the newest frame (R5, #2699: a superseded writer may have sent
//! what the next one never kept, so the client compares from the top, `replica::sync`), older than a frame already
//! let go, newer than anything sent, or when the gateway holds nothing for the grant (it restarted). Resume by cursor
//! with a plain "start again" is Discord's gateway design.
//!
//! A grant's kept frames are bounded twice: [`KEPT`] frames and [`KEPT_BYTES`] bytes, the oldest let go first (the
//! newest is always kept). A grant with no socket for [`crate::RESUME_WINDOW`] is let go whole; if it is held again,
//! its new frames start after a gap ([`Kept::after_gap`]), and a cursor from before them cannot resume. So do a
//! grant's frames from a new lineage or zone: two zones never share a counter, so a version from one says nothing of
//! the other's.
//!
//! Several frames can share a version: a refusal does not move it, nor do two answers in one tick. So a client also
//! says how many frames it applied at its cursor's version (`seen`, 1 when it does not say), and gets the rest of
//! them before the frames after its cursor. Without the count a refusal at the cursor's version was never replayed,
//! and an agent that dropped before it arrived waited for it forever.

use std::collections::VecDeque;

use replica::encode::Value;

/// Frames kept per grant.
pub const KEPT: usize = 256;
/// Bytes of frames kept per grant, at most (the newest frame is kept whatever its size). An answer is a few hundred
/// bytes, so [`KEPT`] of them fit; a grant answered with large frames keeps fewer, not more memory.
pub const KEPT_BYTES: usize = 256 << 10;

/// Told to a client whose cursor cannot be resumed from: it must fetch its state again and start a new stream.
pub const CANNOT_RESUME: &str = "stream.cannot-resume";
/// Told to a client that resumed: the kept frames after its cursor follow.
pub const RESUMED: &str = "stream.resumed";
/// Told to a client that gave no cursor: its stream starts now.
pub const STARTED: &str = "stream.started";

/// A version as the stream orders it: frames of one lineage and zone, ordered by (epoch, sequence).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    /// The lineage and zone, as their bytes in the version.
    pub place: (Value, Value),
    pub epoch: u64,
    pub sequence: u64,
}

impl Cursor {
    /// Reads a version value; `None` if it is not `[lineage, zone, epoch, sequence]`.
    pub fn from_value(v: &Value) -> Option<Cursor> {
        let Value::Array(a) = v else { return None };
        match a.as_slice() {
            [
                lineage @ Value::Bytes(_),
                zone @ Value::Array(_),
                Value::Uint(e),
                Value::Uint(s),
            ] => Some(Cursor {
                place: (lineage.clone(), zone.clone()),
                epoch: *e,
                sequence: *s,
            }),
            _ => None,
        }
    }

    /// Its epoch and sequence, by which frames of one lineage and zone are ordered.
    fn version(&self) -> (u64, u64) {
        (self.epoch, self.sequence)
    }
}

/// What a client signing in with a cursor gets.
#[derive(Debug, PartialEq, Eq)]
pub enum Resume {
    /// The frames after its cursor, oldest first (possibly none).
    Resumed(Vec<Vec<u8>>),
    /// It must start again.
    CannotResume,
}

/// One kept frame: its version's epoch and sequence, and its bytes. Its lineage and zone are its grant's, held once in
/// [`Kept`]: a frame costs a 32-byte slot and its bytes' allocation (208 bytes for a frame of 163). When each frame
/// held its own copy of them (#5696), its slot was 104 bytes and three more allocations came with it (424 bytes).
struct Frame {
    version: (u64, u64),
    bytes: Box<[u8]>,
}

/// One grant's kept frames.
#[derive(Default)]
pub struct Kept {
    /// The lineage and zone of every frame kept, once for them all.
    place: Option<(Value, Value)>,
    frames: VecDeque<Frame>,
    /// The version (epoch and sequence) of the newest frame let go in the lineage and zone kept now, if any was, and
    /// how many frames at that version were let go.
    dropped: Option<((u64, u64), usize)>,
    /// The bytes of the frames kept.
    bytes: usize,
    /// The grant was let go, or its stream moved to another lineage or zone, before these frames were kept: what came
    /// before them is not here.
    gap: bool,
}

impl Kept {
    /// A grant's frames kept again after it was let go: a cursor at or before the first of them cannot resume, since
    /// frames sent before them may have been let go unseen.
    pub fn after_gap() -> Kept {
        Kept {
            gap: true,
            ..Kept::default()
        }
    }

    /// How many frames are kept, and their bytes.
    pub fn size(&self) -> (usize, usize) {
        (self.frames.len(), self.bytes)
    }

    /// Keeps a frame the world sent, with its version.
    pub fn push(&mut self, at: Cursor, frame: Vec<u8>) {
        let version = at.version();
        if self.place.as_ref() != Some(&at.place) {
            if self.place.is_some() {
                // Another lineage or zone, with its own counter: nothing kept before it can be resumed into it, nor
                // can a cursor at or before its first frame, whose versions say nothing of what came before them.
                self.frames.clear();
                self.bytes = 0;
                self.dropped = None;
                self.gap = true;
            }
            self.place = Some(at.place);
        }
        if self.frames.len() == KEPT {
            self.pop();
        }
        self.bytes += frame.len();
        self.frames.push_back(Frame {
            version,
            bytes: frame.into_boxed_slice(),
        });
        while self.bytes > KEPT_BYTES && self.frames.len() > 1 {
            self.pop();
        }
    }

    /// Lets the oldest frame go; `false` when none is kept.
    fn pop(&mut self) -> bool {
        let Some(f) = self.frames.pop_front() else {
            return false;
        };
        self.bytes -= f.bytes.len();
        let n = match self.dropped {
            Some((d, n)) if d == f.version => n + 1,
            _ => 1,
        };
        self.dropped = Some((f.version, n));
        true
    }

    /// The frames a client has not applied: those at `cursor` after the first `seen` of them, then those after it;
    /// or [`Resume::CannotResume`], also when one of them was let go.
    pub fn resume(&self, cursor: &Cursor, seen: usize) -> Resume {
        let (Some(place), Some(oldest), Some(newest)) =
            (&self.place, self.frames.front(), self.frames.back())
        else {
            return Resume::CannotResume;
        };
        let at = cursor.version();
        if self.gap && at <= oldest.version {
            return Resume::CannotResume;
        }
        let let_go_at_cursor = match self.dropped {
            Some((d, _)) if d > at => return Resume::CannotResume,
            Some((d, n)) if d == at => n,
            _ => 0,
        };
        if *place != cursor.place
            || newest.version.0 != cursor.epoch
            || at > newest.version
            || seen < let_go_at_cursor
        {
            return Resume::CannotResume;
        }
        let mut skip = seen - let_go_at_cursor;
        let mut frames = Vec::new();
        for f in &self.frames {
            if f.version == at && skip > 0 {
                skip -= 1;
            } else if f.version >= at {
                frames.push(f.bytes.to_vec());
            }
        }
        Resume::Resumed(frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(epoch: u64, sequence: u64) -> Cursor {
        Cursor {
            place: (
                Value::Bytes(vec![1; 16]),
                Value::Array(vec![Value::Bytes(vec![1; 16]), Value::Uint(0)]),
            ),
            epoch,
            sequence,
        }
    }

    #[test]
    fn a4_resumes_after_the_cursor_within_the_newest_epoch() {
        let mut k = Kept::default();
        for (e, s) in [(1, 1), (1, 2), (2, 3), (2, 4)] {
            k.push(at(e, s), vec![u8::try_from(s).unwrap()]);
        }
        assert_eq!(k.resume(&at(2, 3), 1), Resume::Resumed(vec![vec![4]]));
        assert_eq!(k.resume(&at(2, 4), 1), Resume::Resumed(vec![]));
    }

    #[test]
    fn r5_a3_a_cursor_from_another_epoch_never_resumes() {
        let mut k = Kept::default();
        for (e, s) in [(1, 1), (1, 2), (2, 3), (2, 4)] {
            k.push(at(e, s), vec![u8::try_from(s).unwrap()]);
        }
        assert_eq!(
            k.resume(&at(1, 2), 1),
            Resume::CannotResume,
            "an older epoch"
        );
        assert_eq!(
            k.resume(&at(3, 0), 1),
            Resume::CannotResume,
            "a later epoch"
        );
    }

    #[test]
    fn a4_cannot_resume_from_a_frame_let_go_from_the_future_or_from_nothing() {
        let mut k = Kept::default();
        assert_eq!(k.resume(&at(1, 0), 1), Resume::CannotResume, "nothing kept");
        for s in 0..(KEPT as u64 + 10) {
            k.push(at(1, s), vec![]);
        }
        assert_eq!(k.resume(&at(1, 5), 1), Resume::CannotResume, "let go");
        assert!(matches!(k.resume(&at(1, 9), 1), Resume::Resumed(f) if f.len() == KEPT));
        assert_eq!(k.resume(&at(1, 10_000), 1), Resume::CannotResume, "future");
        let mut other = at(1, 5);
        other.place.0 = Value::Bytes(vec![2; 16]);
        assert_eq!(k.resume(&other, 1), Resume::CannotResume, "another lineage");
    }

    #[test]
    fn frames_sharing_a_version_resume_after_the_ones_seen() {
        let mut k = Kept::default();
        // An answer moves the version to 1; two refusals do not; the next answer moves it to 2.
        for (s, f) in [(1, 1), (1, 2), (1, 3), (2, 4)] {
            k.push(at(1, s), vec![f]);
        }
        assert_eq!(
            k.resume(&at(1, 1), 1),
            Resume::Resumed(vec![vec![2], vec![3], vec![4]])
        );
        assert_eq!(
            k.resume(&at(1, 1), 2),
            Resume::Resumed(vec![vec![3], vec![4]])
        );
        assert_eq!(
            k.resume(&at(1, 1), 0),
            Resume::Resumed(vec![vec![1], vec![2], vec![3], vec![4]])
        );
        assert_eq!(k.resume(&at(1, 1), 9), Resume::Resumed(vec![vec![4]]));
        assert_eq!(k.resume(&at(1, 2), 1), Resume::Resumed(vec![]));
    }

    #[test]
    fn frames_are_kept_to_a_byte_bound_and_the_newest_always() {
        let mut k = Kept::default();
        let big = KEPT_BYTES / 4;
        for s in 1..=8 {
            k.push(at(1, s), vec![0; big]);
        }
        assert_eq!(k.size(), (4, 4 * big), "the oldest four let go");
        assert_eq!(k.resume(&at(1, 3), 1), Resume::CannotResume, "4 let go");
        assert!(matches!(k.resume(&at(1, 4), 1), Resume::Resumed(f) if f.len() == 4));
        assert!(matches!(k.resume(&at(1, 5), 1), Resume::Resumed(f) if f.len() == 3));
        k.push(at(1, 9), vec![0; KEPT_BYTES * 2]);
        assert_eq!(k.size(), (1, KEPT_BYTES * 2), "one frame over the bound");
        assert!(matches!(k.resume(&at(1, 8), 1), Resume::Resumed(f) if f.len() == 1));
    }

    #[test]
    fn after_a_gap_a_cursor_from_before_cannot_resume() {
        let mut k = Kept::after_gap();
        for s in [5, 6, 7] {
            k.push(at(1, s), vec![u8::try_from(s).unwrap()]);
        }
        assert_eq!(
            k.resume(&at(1, 2), 1),
            Resume::CannotResume,
            "frames 3 and 4 may be lost"
        );
        assert_eq!(
            k.resume(&at(1, 5), 1),
            Resume::CannotResume,
            "at the first frame"
        );
        assert_eq!(k.resume(&at(1, 6), 1), Resume::Resumed(vec![vec![7]]));
    }

    #[test]
    fn every_kept_cursor_in_the_newest_epoch_resumes_and_any_other_cannot() {
        let mut k = Kept::default();
        let mut sent = Vec::new();
        for s in 1..=(KEPT as u64 + 40) {
            let e = if s <= 100 { 1 } else { 2 };
            k.push(at(e, s), s.to_be_bytes().to_vec());
            sent.push((at(e, s), s.to_be_bytes().to_vec()));
        }
        let first_kept = sent.len() - KEPT;
        for (i, (c, _)) in sent.iter().enumerate() {
            let got = k.resume(c, 1);
            if i >= first_kept && c.epoch == 2 {
                let after = sent[i + 1..].iter().map(|(_, f)| f.clone()).collect();
                assert_eq!(got, Resume::Resumed(after), "kept, at {}", c.sequence);
            } else {
                assert_eq!(got, Resume::CannotResume, "at {}", c.sequence);
            }
        }
        assert_eq!(k.resume(&at(2, 9_999), 1), Resume::CannotResume);
        assert_eq!(CANNOT_RESUME, "stream.cannot-resume");
    }

    #[test]
    fn a_new_zone_resumes_only_after_its_first_frame() {
        let there = |sequence| {
            let mut c = at(1, sequence);
            c.place.1 = Value::Array(vec![Value::Bytes(vec![2; 16]), Value::Uint(0)]);
            c
        };
        // Away in one zone while the stream went to another and back: frame 4 of the first is not kept.
        let mut k = Kept::default();
        k.push(there(3), vec![3]);
        k.push(there(4), vec![4]);
        k.push(at(1, 1), vec![1]);
        k.push(there(5), vec![5]);
        assert_eq!(k.size(), (1, 1));
        assert_eq!(k.resume(&there(3), 1), Resume::CannotResume, "4 is lost");
        // Another zone's frame at the same version as the cursor is not one the client applied.
        let mut k = Kept::default();
        k.push(at(1, 5), vec![0]);
        for s in 5..=7 {
            k.push(there(s), vec![u8::try_from(s).unwrap()]);
        }
        assert_eq!(k.resume(&there(5), 1), Resume::CannotResume, "at its first");
        assert_eq!(k.resume(&there(6), 1), Resume::Resumed(vec![vec![7]]));
        assert_eq!(k.resume(&at(1, 5), 1), Resume::CannotResume, "the old zone");
    }

    #[test]
    fn a_kept_frame_slot_is_32_bytes() {
        assert_eq!(std::mem::size_of::<Frame>(), 32);
    }

    #[test]
    fn a_frame_not_seen_and_let_go_at_the_cursor_cannot_be_resumed() {
        let mut k = Kept::default();
        // Three frames at version 1, then enough at version 2 to let two of the three go.
        for _ in 0..3 {
            k.push(at(1, 1), vec![1]);
        }
        for _ in 0..(KEPT - 1) {
            k.push(at(1, 2), vec![2]);
        }
        assert_eq!(
            k.resume(&at(1, 1), 1),
            Resume::CannotResume,
            "the second was let go"
        );
        assert!(matches!(k.resume(&at(1, 1), 2), Resume::Resumed(f) if f.len() == KEPT));
        assert!(matches!(k.resume(&at(1, 1), 3), Resume::Resumed(f) if f.len() == KEPT - 1));
    }
}
