//! The shipper on a fake clock and the in-memory store (O3, #2732).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use directoryd::directory::Directory;
use directoryd::directory::store::Memory;
use replica::encode::Name;
use replica::ids::{Id, Scope};

use super::*;

#[derive(Clone, Default)]
struct Fake(Arc<AtomicU64>);

impl Fake {
    fn advance(&self, us: u64) {
        self.0.fetch_add(us, Ordering::SeqCst);
    }
}

impl Clock for Fake {
    fn now_us(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

const LINEAGE: [u8; 16] = [0x11; 16];

fn zone() -> Id {
    Id::new(Scope([0x22; 16]), 1).expect("an id")
}

fn shipper(store: &Memory, clock: Fake) -> Shipper<&Memory, Fake> {
    let mut dir = Directory::new(store, Name::new("machine-a").expect("a name"));
    dir.set_build(&LINEAGE, zone(), &[0x12; 34]).expect("pins");
    let claim = dir.claim(&LINEAGE, zone()).expect("claims");
    Shipper::open(dir, claim, LINEAGE, zone(), b"header", 0, clock).expect("opens")
}

fn item(record: u64, stakes: bool) -> Item {
    Item {
        record,
        bytes: record.to_le_bytes().to_vec(),
        acts: 2,
        stakes,
    }
}

/// A world that acts every 50 ms tick: a piece about every 10 s, none holding an act older than 10 s when it lands,
/// and the rebuild's fetch reads every record back in order.
#[test]
fn a1_pieces_land_inside_the_loss_bar() {
    let store = Memory::default();
    let clock = Fake::default();
    let mut s = shipper(&store, clock.clone());
    let mark = s.mark();
    let mut acked: Vec<(u64, u64)> = Vec::new();
    let mut worst = 0;
    for n in 0..1_200u64 {
        s.push(item(n, false)).expect("pushes");
        acked.push((n, clock.now_us()));
        let before = mark.landed();
        s.poll().expect("polls");
        for &(r, t) in &acked[before as usize..mark.landed() as usize] {
            assert!(r < mark.landed());
            worst = worst.max(clock.now_us() - t);
        }
        clock.advance(50_000);
    }
    assert!(worst <= LOSS_BAR_US, "an act {worst} µs old when it landed");
    let up = mark.uploads();
    assert!((6..=7).contains(&up.pieces), "{up:?}");
    assert_eq!(up.marks, 0, "no act with stakes, no directory write");
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    let got: Vec<Vec<u8>> = f.pieces.iter().flat_map(|p| p.records.clone()).collect();
    assert_eq!(got.len() as u64, mark.landed());
    assert!(
        got.iter()
            .enumerate()
            .all(|(i, b)| *b == (i as u64).to_le_bytes())
    );
    assert!(mark.gauges().unshipped_us < LOSS_BAR_US);
}

/// An act that cannot be undone seals its piece at the next poll and moves the directory's mark before it is
/// released.
#[test]
fn a2_stakes_wait_for_the_directory_mark() {
    let store = Memory::default();
    let clock = Fake::default();
    let mut s = shipper(&store, clock.clone());
    let mark = s.mark();
    s.push(item(0, false)).expect("pushes");
    s.push(item(1, true)).expect("pushes");
    assert_eq!(mark.recorded(), 0);
    s.poll().expect("polls");
    assert_eq!((mark.landed(), mark.recorded()), (2, 2));
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(f.record.mark, Some(1));
    assert_eq!(mark.uploads().marks, 1);
}

/// A rebuild fetches the one newest checkpoint and only the pieces from the one the log resumes in.
#[test]
fn a3_one_checkpoint_and_the_pieces_after_it() {
    let dir = std::env::temp_dir().join(format!("o3-ckpt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    let store = Memory::default();
    let clock = Fake::default();
    let mut s = shipper(&store, clock.clone()).checkpoints(&dir, 0);
    for n in 0..30u64 {
        s.push(item(n, false)).expect("pushes");
        if n % 10 == 9 {
            clock.advance(LOSS_BAR_US);
            s.poll().expect("polls");
        }
        if n == 14 {
            std::fs::write(dir.join(format!("ckpt-{:020}", 15)), b"checkpoint 15").expect("writes");
        }
    }
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    let (record, bytes) = f.checkpoint.expect("a checkpoint");
    assert_eq!((record, bytes.as_slice()), (15, &b"checkpoint 15"[..]));
    let firsts: Vec<u64> = f.pieces.iter().map(|p| p.first).collect();
    assert_eq!(
        firsts,
        vec![10, 20],
        "the piece holding record 15, then the next"
    );
    assert_eq!(s.mark().uploads().checkpoints, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A still world (no new records, no new checkpoint) uploads nothing for ten minutes.
#[test]
fn a4_a_still_world_uploads_nothing() {
    let dir = std::env::temp_dir().join(format!("o3-still-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    let store = Memory::default();
    let clock = Fake::default();
    let mut s = shipper(&store, clock.clone()).checkpoints(&dir, 0);
    s.push(item(0, false)).expect("pushes");
    std::fs::write(dir.join(format!("ckpt-{:020}", 1)), b"checkpoint 1").expect("writes");
    s.flush().expect("flushes");
    // The checkpoint at the last record landed names the landed piece that ends there (#7660), never one not landed.
    let p = Pointer::read(
        &store
            .get(&pointer_key(&LINEAGE, zone()))
            .expect("reads")
            .expect("a pointer")
            .bytes,
    )
    .expect("a pointer");
    assert_eq!((p.record, p.from), (1, 0));
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(
        f.pieces.first().map(|p| p.first),
        Some(0),
        "its piece is read"
    );
    let before = s.mark().uploads();
    let keys = store.keys().len();
    for _ in 0..12_000 {
        clock.advance(50_000);
        s.poll().expect("polls");
    }
    assert_eq!(s.mark().uploads(), before, "ten minutes, nothing new");
    assert_eq!(store.keys().len(), keys);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The records from 0 as a full-history reader reads them, each with its number.
fn from_zero(store: &Memory) -> Vec<(u64, Vec<u8>)> {
    let key = WorldRecord::key(&LINEAGE, zone());
    let rec = WorldRecord::read(&store.get(&key).expect("reads").expect("a record").bytes)
        .expect("a record");
    let (mut at, mut out) = (0, Vec::new());
    while let Some((_, p, _)) = piece_at(store, &rec, at).expect("a piece") {
        for r in p.records {
            out.push((at, r));
            at += 1;
        }
    }
    out
}

/// O3b (#3458) A4: the directory's mark moves with the checkpoint pointer, and a restore that died before its first
/// upload leaves a claim the next restore reads past: no record past the mark is lost, and the history read from
/// record 0 holds every record once, in order.
#[test]
fn o3b_a4_mark_follows_the_pointer_and_an_empty_claim_loses_nothing() {
    let dir = std::env::temp_dir().join(format!("o3b-a4-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    let store = Memory::default();
    let clock = Fake::default();
    let mut a = shipper(&store, clock.clone()).checkpoints(&dir, 0);
    for n in 0..30u64 {
        a.push(item(n, false)).expect("pushes");
        if n % 10 == 9 {
            clock.advance(LOSS_BAR_US);
            a.poll().expect("polls");
        }
        if n == 14 {
            std::fs::write(dir.join(format!("ckpt-{:020}", 15)), b"checkpoint 15").expect("writes");
        }
    }
    // The pointer moved once (checkpoint 15, after the piece at 10 landed): the mark is the last record landed then.
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(f.record.mark, Some(19), "the mark follows the pointer");
    assert_eq!(a.mark().recorded(), 20);
    // A restore claims and dies before its first upload: a claim from 20 with no piece.
    let mut b = Directory::new(&store, Name::new("machine-b").expect("a name"));
    assert_eq!(b.claim(&LINEAGE, zone()).expect("claims").takeover.from, 20);
    // The next restore still reads the lost writer's pieces past the mark.
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    let got: Vec<u64> = f.pieces.iter().map(|p| p.first).collect();
    assert_eq!(got, vec![10, 20], "the pieces past the mark are read");
    let mut c = Directory::new(&store, Name::new("machine-c").expect("a name"));
    let claim = c.claim(&LINEAGE, zone()).expect("claims");
    assert_eq!(claim.takeover.from, 20);
    let mut s =
        Shipper::open(c, claim, LINEAGE, zone(), b"header", 20, clock.clone()).expect("opens");
    for p in &f.pieces {
        for (i, r) in p.records.iter().enumerate() {
            let record = p.first + i as u64;
            s.push(Item {
                record,
                bytes: r.clone(),
                acts: 2,
                stakes: false,
            })
            .expect("pushes");
        }
    }
    s.flush().expect("flushes");
    let all = from_zero(&store);
    assert_eq!(all.len(), 30, "every record from 0");
    for (n, (at, r)) in all.iter().enumerate() {
        assert_eq!(
            (*at, r.as_slice()),
            (n as u64, &item(n as u64, false).bytes[..])
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #7660: a world restored, taken over and lost again seconds later is restored again with every shipped record.
/// Its folder's checkpoint is at its first record, before its first piece; the pointer never names a piece that has
/// not landed, so the one in force stays and the pieces it was restored from are still read. Once its first piece
/// lands, the checkpoint ships naming it.
#[test]
fn a_takeover_lost_before_its_first_piece_is_restored_again() {
    let root = std::env::temp_dir().join(format!("o3-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (dir_a, dir_c) = (root.join("a"), root.join("c"));
    std::fs::create_dir_all(&dir_a).expect("a folder");
    std::fs::create_dir_all(&dir_c).expect("a folder");
    let store = Memory::default();
    let clock = Fake::default();
    let mut a = shipper(&store, clock.clone()).checkpoints(&dir_a, 0);
    for n in 0..20u64 {
        a.push(item(n, false)).expect("pushes");
        if n == 14 {
            std::fs::write(dir_a.join(format!("ckpt-{:020}", 15)), b"checkpoint 15")
                .expect("writes");
        }
        if n % 10 == 9 {
            clock.advance(LOSS_BAR_US);
            a.poll().expect("polls");
        }
    }
    // The lost writer's records end at the mark.
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(f.record.mark, Some(19));
    // The restored world claims from 20, with its checkpoint at 20, and is lost before its first piece.
    let mut c = Directory::new(&store, Name::new("machine-c").expect("a name"));
    let claim = c.claim(&LINEAGE, zone()).expect("claims");
    assert_eq!(claim.takeover.from, 20);
    std::fs::write(dir_c.join(format!("ckpt-{:020}", 20)), b"checkpoint 20").expect("writes");
    let mut s = Shipper::open(c, claim, LINEAGE, zone(), b"header", 20, clock.clone())
        .expect("opens")
        .checkpoints(&dir_c, 0);
    s.poll().expect("polls");
    assert_eq!(
        s.mark().uploads().checkpoints,
        0,
        "no pointer to a piece not landed"
    );
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(f.checkpoint.map(|c| c.0), Some(15));
    let firsts: Vec<u64> = f.pieces.iter().map(|p| p.first).collect();
    assert_eq!(firsts, vec![10], "the pieces it was restored from");
    assert_eq!(from_zero(&store).len(), 20, "every shipped record");
    // Its first piece lands: the checkpoint ships, naming it.
    s.push(item(20, false)).expect("pushes");
    clock.advance(LOSS_BAR_US);
    s.poll().expect("polls");
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(f.checkpoint.map(|c| c.0), Some(20));
    let firsts: Vec<u64> = f.pieces.iter().map(|p| p.first).collect();
    assert_eq!(firsts, vec![20]);
    let _ = std::fs::remove_dir_all(&root);
}

/// #7660 review: a claim that takes over writes the pointer in force again under its own epoch, though it ships none
/// of its own until its first piece lands, so a fenced writer still running cannot replace it.
#[test]
fn a_fenced_writer_cannot_replace_the_pointer_after_a_takeover() {
    let root = std::env::temp_dir().join(format!("o3-fenced-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (dir_a, dir_c) = (root.join("a"), root.join("c"));
    std::fs::create_dir_all(&dir_a).expect("a folder");
    std::fs::create_dir_all(&dir_c).expect("a folder");
    let store = Memory::default();
    let clock = Fake::default();
    let mut a = shipper(&store, clock.clone()).checkpoints(&dir_a, 0);
    for n in 0..20u64 {
        a.push(item(n, false)).expect("pushes");
        if n == 14 {
            std::fs::write(dir_a.join(format!("ckpt-{:020}", 15)), b"checkpoint 15")
                .expect("writes");
        }
        if n % 10 == 9 {
            clock.advance(LOSS_BAR_US);
            a.poll().expect("polls");
        }
    }
    let read = || {
        Pointer::read(
            &store
                .get(&pointer_key(&LINEAGE, zone()))
                .expect("reads")
                .expect("a pointer")
                .bytes,
        )
        .expect("a pointer")
    };
    let was = read();
    // C takes over and opens its shipper: the pointer is the same checkpoint, under C's epoch.
    let mut c = Directory::new(&store, Name::new("machine-c").expect("a name"));
    let claim = c.claim(&LINEAGE, zone()).expect("claims");
    let epoch = claim.takeover.epoch;
    assert!(epoch > was.epoch);
    let _s = Shipper::open(c, claim, LINEAGE, zone(), b"header", 20, clock.clone())
        .expect("opens")
        .checkpoints(&dir_c, 0);
    assert_eq!(
        read(),
        Pointer {
            epoch,
            ..was.clone()
        }
    );
    // A, fenced but still running, lands a piece and ships a checkpoint: its pointer write is refused.
    a.push(item(20, false)).expect("pushes");
    std::fs::write(dir_a.join(format!("ckpt-{:020}", 21)), b"checkpoint 21").expect("writes");
    clock.advance(LOSS_BAR_US);
    assert_eq!(
        a.poll().err().map(|e| e.name),
        Some("precondition-failed"),
        "the fenced writer's pointer is refused"
    );
    assert_eq!(read(), Pointer { epoch, ..was }, "the pointer is C's still");
    let _ = std::fs::remove_dir_all(&root);
}

/// #7696: the pointer in the store, read.
fn pointer_in(store: &Memory) -> Option<Pointer> {
    store
        .get(&pointer_key(&LINEAGE, zone()))
        .expect("reads")
        .map(|o| Pointer::read(&o.bytes).expect("a pointer"))
}

/// #7696: A ships records 0 to 19 (19 holds an act that cannot be undone, so the directory's mark reaches it), with a
/// checkpoint at 15 when `checkpoint`; A keeps running.
fn a_until_19<'a>(
    store: &'a Memory,
    clock: &Fake,
    dir_a: &Path,
    checkpoint: bool,
) -> Shipper<&'a Memory, Fake> {
    let mut a = shipper(store, clock.clone()).checkpoints(dir_a, 0);
    for n in 0..20u64 {
        a.push(item(n, n == 19)).expect("pushes");
        if checkpoint && n == 14 {
            std::fs::write(dir_a.join(format!("ckpt-{:020}", 15)), b"checkpoint 15")
                .expect("writes");
        }
        if n % 10 == 9 {
            clock.advance(LOSS_BAR_US);
            a.poll().expect("polls");
        }
    }
    a
}

/// #7696: the fenced A lands record 20 and ships a checkpoint at 21, past C's `from`; its other writes may be refused.
fn a_puts_past_the_fence(a: &mut Shipper<&Memory, Fake>, clock: &Fake, dir_a: &Path) {
    a.push(item(20, false)).expect("pushes");
    std::fs::write(dir_a.join(format!("ckpt-{:020}", 21)), b"checkpoint 21").expect("writes");
    clock.advance(LOSS_BAR_US);
    let _ = a.poll();
}

/// #7696: C ships records 20 to 29 and a checkpoint at 25.
fn c_ships(c: &mut Shipper<&Memory, Fake>, clock: &Fake, dir_c: &Path) -> R<()> {
    for n in 20..30u64 {
        c.push(item(n, false)).expect("pushes");
    }
    std::fs::write(dir_c.join(format!("ckpt-{:020}", 25)), b"checkpoint 25").expect("writes");
    clock.advance(LOSS_BAR_US);
    c.poll()
}

/// #7696: a takeover that opened with no pointer, then a fenced writer that creates one past its `from`: a rebuild
/// skips that pointer, and the takeover's own first checkpoint replaces it.
#[test]
fn a_pointer_a_fenced_writer_creates_after_a_takeover_is_skipped_and_replaced() {
    let root = std::env::temp_dir().join(format!("o3-fence-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (dir_a, dir_c) = (root.join("a"), root.join("c"));
    std::fs::create_dir_all(&dir_a).expect("a folder");
    std::fs::create_dir_all(&dir_c).expect("a folder");
    let store = Memory::default();
    let clock = Fake::default();
    let mut a = a_until_19(&store, &clock, &dir_a, false);
    assert_eq!(pointer_in(&store), None, "no pointer yet");
    let mut d = Directory::new(&store, Name::new("machine-c").expect("a name"));
    let claim = d.claim(&LINEAGE, zone()).expect("claims");
    let (epoch, from) = (claim.takeover.epoch, claim.takeover.from);
    assert_eq!(from, 20, "C continues after the mark");
    let mut c = Shipper::open(d, claim, LINEAGE, zone(), b"header", from, clock.clone())
        .expect("opens")
        .checkpoints(&dir_c, 0);
    // A, fenced but running, creates the pointer: its checkpoint holds record 20, C's.
    a_puts_past_the_fence(&mut a, &clock, &dir_a);
    let fenced = pointer_in(&store).expect("A's pointer");
    assert!(fenced.epoch < epoch && fenced.record == 21, "{fenced:?}");
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(
        f.checkpoint, None,
        "the fenced pointer is skipped: {:?}",
        f.log
    );
    assert_eq!(
        f.pieces.first().map(|p| p.first),
        Some(0),
        "read from record 0"
    );
    // C's first checkpoint replaces it.
    c_ships(&mut c, &clock, &dir_c).expect("C's checkpoint ships");
    let p = pointer_in(&store).expect("C's pointer");
    assert_eq!((p.epoch, p.record), (epoch, 25));
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(f.checkpoint.map(|c| c.0), Some(25));
    let _ = std::fs::remove_dir_all(&root);
}

/// #7696: a fenced writer that puts its pointer after the takeover's claim and before its shipper opens: the takeover
/// does not adopt it, a rebuild skips it, and the takeover's first checkpoint replaces it.
#[test]
fn a_pointer_a_fenced_writer_puts_before_a_takeover_opens_is_not_adopted() {
    let root = std::env::temp_dir().join(format!("o3-fence-first-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (dir_a, dir_c) = (root.join("a"), root.join("c"));
    std::fs::create_dir_all(&dir_a).expect("a folder");
    std::fs::create_dir_all(&dir_c).expect("a folder");
    let store = Memory::default();
    let clock = Fake::default();
    let mut a = a_until_19(&store, &clock, &dir_a, true);
    assert_eq!(pointer_in(&store).map(|p| p.record), Some(15));
    let mut d = Directory::new(&store, Name::new("machine-c").expect("a name"));
    let claim = d.claim(&LINEAGE, zone()).expect("claims");
    let (epoch, from) = (claim.takeover.epoch, claim.takeover.from);
    assert_eq!(from, 20, "C continues after the mark");
    // A puts first: its pointer moves to 21, past C's `from`.
    a_puts_past_the_fence(&mut a, &clock, &dir_a);
    let fenced = pointer_in(&store).expect("A's pointer");
    assert!(fenced.epoch < epoch && fenced.record == 21, "{fenced:?}");
    let mut c = Shipper::open(d, claim, LINEAGE, zone(), b"header", from, clock.clone())
        .expect("opens")
        .checkpoints(&dir_c, 0);
    assert_eq!(pointer_in(&store), Some(fenced), "C does not adopt it");
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(
        f.checkpoint, None,
        "the fenced pointer is skipped: {:?}",
        f.log
    );
    c_ships(&mut c, &clock, &dir_c).expect("C's checkpoint ships");
    let p = pointer_in(&store).expect("C's pointer");
    assert_eq!((p.epoch, p.record), (epoch, 25));
    let _ = std::fs::remove_dir_all(&root);
}

/// #7696 read: a pointer one takeover fenced stays fenced for each after it. A's pointer (checkpoint 25) is put after
/// C took over from 20; C lands 20 to 29 with no checkpoint; D takes over from 30. D does not adopt A's pointer, and a
/// rebuild skips it, so A's checkpoint is never replayed with C's pieces.
#[test]
fn a_pointer_fenced_by_an_earlier_takeover_is_not_adopted_by_a_later_one() {
    let root = std::env::temp_dir().join(format!("o3-fence-later-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir_a = root.join("a");
    std::fs::create_dir_all(&dir_a).expect("a folder");
    let store = Memory::default();
    let clock = Fake::default();
    let mut a = a_until_19(&store, &clock, &dir_a, false);
    for n in 20..30u64 {
        a.push(item(n, false)).expect("pushes");
    }
    clock.advance(LOSS_BAR_US);
    a.poll().expect("A lands 20 to 29; the mark stays at 19");
    let mut dc = Directory::new(&store, Name::new("machine-c").expect("a name"));
    let claim_c = dc.claim(&LINEAGE, zone()).expect("claims");
    assert_eq!(claim_c.takeover.from, 20);
    let mut c =
        Shipper::open(dc, claim_c, LINEAGE, zone(), b"header", 20, clock.clone()).expect("opens");
    // A, fenced, puts its checkpoint at 25 (its mark move is refused).
    std::fs::write(dir_a.join(format!("ckpt-{:020}", 25)), b"checkpoint 25").expect("writes");
    clock.advance(LOSS_BAR_US);
    let _ = a.poll();
    let fenced = pointer_in(&store).expect("A's pointer");
    assert_eq!((fenced.epoch, fenced.record, fenced.from), (1, 25, 20));
    // C lands its own 20 to 29, the last holding an act that cannot be undone: the mark moves to 29.
    for n in 20..30u64 {
        c.push(item(n, n == 29)).expect("pushes");
    }
    clock.advance(LOSS_BAR_US);
    c.poll().expect("C lands 20 to 29");
    let mut dd = Directory::new(&store, Name::new("machine-d").expect("a name"));
    let claim_d = dd.claim(&LINEAGE, zone()).expect("claims");
    assert_eq!(claim_d.takeover.from, 30, "D continues after C's mark");
    let _d =
        Shipper::open(dd, claim_d, LINEAGE, zone(), b"header", 30, clock.clone()).expect("opens");
    assert_eq!(
        pointer_in(&store),
        Some(fenced),
        "D does not adopt A's pointer"
    );
    let f = fetch(&store, &LINEAGE, zone()).expect("fetches");
    assert_eq!(f.checkpoint, None, "A's checkpoint is skipped: {:?}", f.log);
    assert_eq!(
        f.pieces.first().map(|p| p.first),
        Some(0),
        "read from record 0"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// #7696 read: a takeover that opened with no pointer, then a fenced writer that creates one at the takeover's `from`
/// (so not fenced): the takeover's first checkpoint still replaces it, as it was written under a lower epoch.
#[test]
fn a_pointer_a_fenced_writer_creates_at_a_takeovers_from_is_replaced() {
    let root = std::env::temp_dir().join(format!("o3-fence-at-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (dir_a, dir_c) = (root.join("a"), root.join("c"));
    std::fs::create_dir_all(&dir_a).expect("a folder");
    std::fs::create_dir_all(&dir_c).expect("a folder");
    let store = Memory::default();
    let clock = Fake::default();
    let mut a = a_until_19(&store, &clock, &dir_a, false);
    let mut d = Directory::new(&store, Name::new("machine-c").expect("a name"));
    let claim = d.claim(&LINEAGE, zone()).expect("claims");
    let (epoch, from) = (claim.takeover.epoch, claim.takeover.from);
    let mut c = Shipper::open(d, claim, LINEAGE, zone(), b"header", from, clock.clone())
        .expect("opens")
        .checkpoints(&dir_c, 0);
    std::fs::write(dir_a.join(format!("ckpt-{:020}", 20)), b"checkpoint 20").expect("writes");
    clock.advance(LOSS_BAR_US);
    let _ = a.poll();
    let p = pointer_in(&store).expect("A's pointer");
    assert_eq!((p.epoch, p.record), (1, from), "A's pointer, at C's from");
    c_ships(&mut c, &clock, &dir_c).expect("C's checkpoint ships");
    let p = pointer_in(&store).expect("C's pointer");
    assert_eq!((p.epoch, p.record), (epoch, 25));
    let _ = std::fs::remove_dir_all(&root);
}

/// A piece is read back only when its checksum holds.
#[test]
fn a_piece_checks_its_bytes() {
    let p = Piece {
        header: b"h".to_vec(),
        first: 7,
        records: vec![vec![1, 2], vec![3]],
    };
    let mut b = p.to_bytes().expect("bytes");
    assert_eq!(Piece::read(&b).expect("reads"), p);
    b[3] ^= 1;
    assert_eq!(Piece::read(&b).map_err(|e| e.name), Err("piece-bad"));
}
