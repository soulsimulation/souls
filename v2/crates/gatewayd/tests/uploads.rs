//! A creator's uploads through the gateway (#3697, `uploads.rs`): a picture checked in the child, stripped of its
//! metadata and allowed, then served by its hash; a file that is not one refused by its check's name; a Soul's token
//! refused; and, with every upload held for review, a held upload answered `held` and never served. A model's walkable
//! tops (#5916) are answered as `geometry.floors` rows, or the rule's refusal by name; measured in the check's child
//! after the upload is written, so one cut off by the child's bounds leaves the upload kept and served. The world's
//! limits are counted from the folder (#6583): they hold across a restart, a file sent twice counts once, a crash's
//! `.part` file is removed at start, and the two arguments set the limits.

use std::sync::Arc;

use assets::store::WorldLimits;
use gatewayd::receipts::Receipts;
use gatewayd::token::{Grant, Token, Tokens};
use gatewayd::uploads::{PATH, Uploads, limits};
use gatewayd::{Gateway, Log, socket};
use miniz_oxide::deflate::compress_to_vec_zlib;
use replica::effects::Actor;
use replica::ids::{Id, Scope};

/// The `assets-check` program: `ASSETS_CHECK`, else this build's, built when missing.
fn checker() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("ASSETS_CHECK") {
        return p.into();
    }
    let exe = std::env::current_exe().unwrap();
    let dir = exe.parent().unwrap().parent().unwrap().to_owned();
    let program = dir.join("assets-check");
    if !program.is_file() {
        let mut cmd = std::process::Command::new(env!("CARGO"));
        cmd.args(["build", "-p", "assets", "--bin", "assets-check"]);
        if dir.file_name().is_some_and(|n| n == "release") {
            cmd.arg("--release");
        }
        assert!(cmd.status().unwrap().success(), "assets-check builds");
    }
    program
}

fn crc32(b: &[u8]) -> u32 {
    let mut c = !0u32;
    for &x in b {
        c ^= x as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

fn chunk(out: &mut Vec<u8>, ty: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(ty);
    out.extend_from_slice(data);
    let c = crc32(&out[start..]);
    out.extend_from_slice(&c.to_be_bytes());
}

/// An 8 by 8 RGBA PNG whose tEXt chunk carries `text`.
fn png(text: &str) -> Vec<u8> {
    png_of(text, 0)
}

/// [`png`] with every channel of every pixel `fill`: a different file once the metadata is stripped.
fn png_of(text: &str, fill: u8) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&8u32.to_be_bytes());
    ihdr.extend_from_slice(&8u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"tEXt", text.as_bytes());
    let rows: Vec<u8> = (0..8 * 33)
        .map(|i| if i % 33 == 0 { 0 } else { fill })
        .collect();
    chunk(&mut out, b"IDAT", &compress_to_vec_zlib(&rows, 9));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// One request; the status, the headers' text (lower case) and the body.
async fn http(
    base: &str,
    method: &str,
    path: &str,
    auth: Option<&str>,
    body: &[u8],
) -> (u16, String, Vec<u8>) {
    let mut s = tokio::net::TcpStream::connect(base).await.unwrap();
    let auth = auth.map_or(String::new(), |t| format!("authorization: Bearer {t}\r\n"));
    let head = format!(
        "{method} {path} HTTP/1.1\r\nhost: {base}\r\n{auth}content-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    tokio::io::AsyncWriteExt::write_all(&mut s, head.as_bytes())
        .await
        .unwrap();
    tokio::io::AsyncWriteExt::write_all(&mut s, body)
        .await
        .unwrap();
    let mut out = Vec::new();
    tokio::io::AsyncReadExt::read_to_end(&mut s, &mut out)
        .await
        .unwrap();
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&out[..split]).to_lowercase();
    let mut body = out[split + 4..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        // One chunk is enough for these small answers: its size line, its bytes.
        let line = body.windows(2).position(|w| w == b"\r\n").unwrap();
        let n = usize::from_str_radix(std::str::from_utf8(&body[..line]).unwrap(), 16).unwrap();
        body = body[line + 2..line + 2 + n].to_vec();
    }
    (head[9..12].parse().unwrap(), head, body)
}

fn field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let rest = json.split_once(&format!("\"{key}\":\""))?.1;
    Some(rest.split_once('"')?.0)
}

/// A gateway taking uploads into `dir` (every one held with `hold`), with a creator's and a Soul's tokens.
async fn gateway(tag: &str, hold: bool) -> (String, Token, Token, std::path::PathBuf) {
    gateway_with(tag, hold, |u| u).await
}

/// [`gateway`], its uploads passed through `with` first.
async fn gateway_with(
    tag: &str,
    hold: bool,
    with: impl FnOnce(Uploads) -> Uploads,
) -> (String, Token, Token, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("gatewayd-uploads-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (base, ct, st) = gateway_in(&dir, hold, with).await;
    (base, ct, st, dir)
}

/// A gateway taking uploads into `dir` as it finds it (a restart's), with a creator's and a Soul's tokens.
async fn gateway_in(
    dir: &std::path::Path,
    hold: bool,
    with: impl FnOnce(Uploads) -> Uploads,
) -> (String, Token, Token) {
    let creator = Grant::Actor(Actor::Creator(Id::new(Scope([0xc0; 16]), 1).unwrap()));
    let soul = Grant::Actor(Actor::Soul(Id::new(Scope([0x50; 16]), 1).unwrap()));
    let (ct, st) = (Token::issue(creator).unwrap(), Token::issue(soul).unwrap());
    let lines = format!(
        "{}\n{}\n",
        Tokens::line(creator, &ct.hash()).trim_end(),
        Tokens::line(soul, &st.hash()).trim_end()
    );
    let log: Log = Arc::new(|_| {});
    let gw = Gateway::with_receipts(
        Tokens::read(&lines).unwrap(),
        vec![0x12, 0x20],
        log,
        Receipts::off(),
    );
    let _ = gw
        .uploads
        .set(with(Uploads::open(dir, checker(), hold).unwrap()));
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = tcp.local_addr().unwrap().to_string();
    tokio::spawn(axum::serve(tcp, socket::router(gw)).into_future());
    (base, ct, st)
}

/// The world's limits as these gateway arguments give them.
fn limits_of(args: &[&str]) -> WorldLimits {
    let arg = |name: &str| {
        args.iter()
            .position(|a| *a == name)
            .and_then(|k| args.get(k + 1))
            .map(|v| (*v).to_owned())
    };
    limits(arg).unwrap()
}

/// One upload by the creator: the status and the answer.
async fn send(base: &str, creator: &Token, file: &[u8]) -> (u16, String) {
    let (status, _, body) = http(base, "POST", PATH, Some(creator.reveal()), file).await;
    (status, String::from_utf8(body).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_creator_uploads_a_picture_it_is_stripped_allowed_and_served_by_hash() {
    let (base, creator, soul, dir) = gateway("allow", false).await;
    let file = png("GPSLatitude 52.52 N, the camera's owner");

    assert_eq!(
        http(&base, "POST", PATH, None, &file).await.0,
        401,
        "no token"
    );
    assert_eq!(
        http(&base, "POST", PATH, Some(soul.reveal()), &file)
            .await
            .0,
        401,
        "a Soul's token"
    );

    let (status, _, body) = http(&base, "POST", PATH, Some(creator.reveal()), &file).await;
    let answer = String::from_utf8(body).unwrap();
    println!("upload: {status} {answer}");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(field(&answer, "state"), Some("allowed"));
    assert_eq!(field(&answer, "format"), Some("png"));
    let hash = field(&answer, "hash").unwrap().to_owned();
    assert!(hash.starts_with("1220") && hash.len() == 68, "{hash}");

    let (status, head, served) =
        http(&base, "GET", &format!("/v2/uploads/{hash}"), None, &[]).await;
    assert_eq!(status, 200);
    assert!(head.contains("content-type: image/png"), "{head}");
    assert!(head.contains("immutable"), "{head}");
    assert!(served.starts_with(b"\x89PNG"));
    assert!(
        !served.windows(11).any(|w| w == b"GPSLatitude"),
        "the metadata is stripped"
    );
    assert!(served.len() < file.len());
    assert!(
        dir.join(&hash).is_file(),
        "kept by hash, so it outlasts a restart"
    );

    // Not one of the three formats: refused by the check's own name, and nothing kept.
    let (status, _, body) = http(&base, "POST", PATH, Some(creator.reveal()), b"not a model").await;
    let answer = String::from_utf8(body).unwrap();
    assert_eq!(status, 422, "{answer}");
    assert_eq!(field(&answer, "refused"), Some("upload.format"), "{answer}");
    // Only a hash names a served file.
    assert_eq!(
        http(&base, "GET", "/v2/uploads/..%2Fx", None, &[]).await.0,
        404
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_upload_is_answered_held_and_never_served() {
    let (base, creator, _, dir) = gateway("hold", true).await;
    let (status, _, body) = http(
        &base,
        "POST",
        PATH,
        Some(creator.reveal()),
        &png("a picture"),
    )
    .await;
    let answer = String::from_utf8(body).unwrap();
    println!("held upload: {status} {answer}");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(field(&answer, "state"), Some("held"));
    assert!(field(&answer, "reason").is_some_and(|r| r.contains("review")));
    let hash = field(&answer, "hash").unwrap();
    assert_eq!(
        http(&base, "GET", &format!("/v2/uploads/{hash}"), None, &[])
            .await
            .0,
        404,
        "a held upload is not served"
    );
    assert!(
        dir.join("held").join(hash).is_file(),
        "kept apart for review"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A GLB of flat quads (float positions, u16 indices), each `(y, [x0, z0, x1, z1], up)` in metres.
fn glb(quads: &[(f32, [f32; 4], bool)]) -> Vec<u8> {
    let mut tris = Vec::new();
    for &(y, [x0, z0, x1, z1], up) in quads {
        let (a, b, c, d) = ([x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0]);
        if up {
            tris.extend([[a, b, c], [a, c, d]]);
        } else {
            tris.extend([[a, c, b], [a, d, c]]);
        }
    }
    let mut bin = Vec::new();
    for v in tris.iter().flatten().flatten() {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let positions = bin.len();
    let n = tris.len() * 3;
    for i in 0..n {
        bin.extend_from_slice(&(i as u16).to_le_bytes());
    }
    bin.resize(bin.len().next_multiple_of(4), 0);
    let mut text = format!(
        r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteLength":{positions}}},{{"buffer":0,"byteOffset":{positions},"byteLength":{}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{n},"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":{n},"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{{"mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
        bin.len(),
        n * 2
    );
    while !text.len().is_multiple_of(4) {
        text.push(' ');
    }
    let mut out = b"glTF".to_vec();
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&((12 + 8 + text.len() + 8 + bin.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(text.as_bytes());
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

/// The `tops` of an upload's answer (its last field), as the JSON text it was sent as.
fn tops_of(answer: &str) -> &str {
    assert!(replica::rules::json::parse(answer).is_ok(), "{answer}");
    let (_, t) = answer
        .split_once(",\"tops\":")
        .unwrap_or_else(|| panic!("no tops: {answer}"));
    t.strip_suffix('}').unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_uploaded_model_s_walkable_tops_are_measured_and_answered_as_floor_rows() {
    let (base, creator, _, dir) = gateway("tops", false).await;
    // A 3 m deck 0.3 m high (its top and its underside) and a 1.5 m block top at 1.2 m beside it. Fitted base-centred,
    // x spans -1.5..4.5 m, so the model moves 1.5 m to -x.
    let deck = glb(&[
        (0.3, [-1.5, -1.5, 1.5, 1.5], true),
        (0.0, [-1.5, -1.5, 1.5, 1.5], false),
        (1.2, [3.0, -0.75, 4.5, 0.75], true),
    ]);
    let (status, _, body) = http(&base, "POST", PATH, Some(creator.reveal()), &deck).await;
    let answer = String::from_utf8(body).unwrap();
    println!("model upload: {status} {answer}");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(field(&answer, "format"), Some("glb"));
    assert_eq!(
        tops_of(&answer),
        r#"{"version":1,"floors":[{"top_mm":300,"size_mm":[3000,3000],"at_mm":[-1500,0]}],"higher":[{"top_mm":1200,"size_mm":[1500,1500],"at_mm":[2250,0]}]}"#
    );
    // The same model again: the same rows, kept.
    let (_, _, again) = http(&base, "POST", PATH, Some(creator.reveal()), &deck).await;
    assert_eq!(
        tops_of(&String::from_utf8(again).unwrap()),
        tops_of(&answer)
    );

    // A 5 km floor the check allows and the rule will not measure: kept, and the refusal answered by name.
    let vast = glb(&[(0.0, [0.0, 0.0, 5000.0, 5000.0], true)]);
    let (status, _, body) = http(&base, "POST", PATH, Some(creator.reveal()), &vast).await;
    let answer = String::from_utf8(body).unwrap();
    println!("vast upload: {status} {answer}");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(field(&answer, "state"), Some("allowed"));
    assert!(
        tops_of(&answer).starts_with(r#"{"refused":"tops.too-many-cells","detail":"#),
        "{answer}"
    );

    // A picture has no tops.
    let (_, _, body) = http(&base, "POST", PATH, Some(creator.reveal()), &png("x")).await;
    let answer = String::from_utf8(body).unwrap();
    assert!(!answer.contains("\"tops\""), "{answer}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_top_whose_centre_falls_on_a_half_millimetre_stays_within_it() {
    let row = assets::tops::Row {
        top_mm: 374,
        lo_mm: [-1500, -1501],
        hi_mm: [4651, 1950],
    };
    // x: -1500..4651 centres on 1575.5 mm, so the row is -1500..4650; z the same, -1501..1949.
    assert_eq!(
        gatewayd::uploads::floor_row(&row),
        r#"{"top_mm":374,"size_mm":[6150,3450],"at_mm":[1575,224]}"#
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_measurement_cut_off_by_the_child_s_bounds_leaves_the_upload_kept_and_served() {
    // The tops child never answers, so its time bound cuts every measurement off; the check itself keeps its own bounds.
    // (Before, the real measurer was given 1 ms, and a fast runner measured a small deck within it.)
    use std::os::unix::fs::PermissionsExt;
    let silent =
        std::env::temp_dir().join(format!("gatewayd-uploads-silent-{}", std::process::id()));
    std::fs::create_dir_all(&silent).unwrap();
    let program = silent.join("never-answers");
    std::fs::write(&program, "#!/bin/sh\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (base, creator, _, dir) = gateway_with("tops-cut", false, |u| {
        u.with_tops_checker(assets::child::Checker {
            time: std::time::Duration::from_millis(50),
            ..assets::child::Checker::new(&program)
        })
    })
    .await;
    let deck = glb(&[(0.3, [-1.5, -1.5, 1.5, 1.5], true)]);
    let (status, _, body) = http(&base, "POST", PATH, Some(creator.reveal()), &deck).await;
    let answer = String::from_utf8(body).unwrap();
    println!("cut-off upload: {status} {answer}");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(field(&answer, "state"), Some("allowed"));
    assert!(
        tops_of(&answer)
            .starts_with(r#"{"refused":"tops.limit","detail":"the check ran past 50 ms""#),
        "{answer}"
    );
    // Written before it was measured: on the disk and served.
    let hash = field(&answer, "hash").unwrap();
    assert!(dir.join(hash).is_file());
    assert_eq!(
        http(&base, "GET", &format!("/v2/uploads/{hash}"), None, &[])
            .await
            .0,
        200
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&silent);
}

#[test]
fn the_world_s_quota_is_200_files_and_200_mb_unless_an_argument_says() {
    assert_eq!(
        limits_of(&[]),
        WorldLimits {
            count: 200,
            bytes: 200_000_000
        }
    );
    assert_eq!(
        limits_of(&["--uploads-most-files", "7"]),
        WorldLimits {
            count: 7,
            bytes: 200_000_000
        }
    );
    assert_eq!(
        limits_of(&["--uploads-most-bytes", "9000"]),
        WorldLimits {
            count: 200,
            bytes: 9_000
        }
    );
    assert!(limits(|n| (n == "--uploads-most-bytes").then(|| "a lot".to_owned())).is_err());
}

/// #6471 A1: with `--uploads-most-files 2` the third upload is refused `upload.quota`, with the world's count, bytes
/// and limits, before its check; the files already kept are listed, each with its hash, format, bytes and state.
#[tokio::test(flavor = "multi_thread")]
async fn a6471_a1_the_third_upload_over_a_two_file_quota_is_refused_with_the_counts() {
    let two = limits_of(&["--uploads-most-files", "2"]);
    let (base, creator, soul, dir) = gateway_with("quota", false, |u| u.with_limits(two)).await;
    let mut hashes = Vec::new();
    for fill in [1, 2] {
        let (status, answer) = send(&base, &creator, &png_of("a picture", fill)).await;
        assert_eq!(status, 200, "{answer}");
        hashes.push(field(&answer, "hash").unwrap().to_owned());
    }
    let (status, answer) = send(&base, &creator, &png_of("a third picture", 3)).await;
    println!("the third: {status} {answer}");
    assert_eq!(status, 422, "{answer}");
    assert_eq!(field(&answer, "refused"), Some("upload.quota"));
    for figure in [
        "\"files\":2,",
        "\"most_files\":2,",
        "\"most_bytes\":200000000",
    ] {
        assert!(answer.contains(figure), "{figure} in {answer}");
    }
    // The same file sent again is no new file: it counts nothing and is taken.
    let (status, answer) = send(&base, &creator, &png_of("a picture", 1)).await;
    assert_eq!(status, 200, "the same file again: {answer}");
    // The list, the creator's only.
    let (status, _, body) = http(&base, "GET", "/v2/uploads", Some(creator.reveal()), b"").await;
    let list = String::from_utf8(body).unwrap();
    println!("the list: {list}");
    assert_eq!(status, 200, "{list}");
    for h in &hashes {
        assert!(
            list.contains(&format!("{{\"hash\":\"{h}\",\"format\":\"png\",\"bytes\":")),
            "{h} listed: {list}"
        );
    }
    assert_eq!(list.matches("\"state\":\"allowed\"").count(), 2, "{list}");
    assert!(list.contains("\"files\":2,"), "{list}");
    let (status, _, _) = http(&base, "GET", "/v2/uploads", Some(soul.reveal()), b"").await;
    assert_eq!(status, 401, "a Soul's token lists nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #6471: a held upload is listed held and removed without asking the world (no kind can name one), freeing its
/// share of the quota; an unknown hash is `upload.unknown`, and a Soul's token removes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a6471_a_held_upload_is_listed_held_and_removed_freeing_the_quota() {
    let one = limits_of(&["--uploads-most-files", "1"]);
    let (base, creator, soul, dir) =
        gateway_with("remove-held", true, |u| u.with_limits(one)).await;
    let (status, answer) = send(&base, &creator, &png("held")).await;
    assert_eq!(status, 200, "{answer}");
    let hash = field(&answer, "hash").unwrap().to_owned();
    let (_, _, body) = http(&base, "GET", "/v2/uploads", Some(creator.reveal()), b"").await;
    let list = String::from_utf8(body).unwrap();
    assert!(
        list.contains(&format!("\"hash\":\"{hash}\"")) && list.contains("\"state\":\"held\""),
        "{list}"
    );
    let (status, answer) = send(&base, &creator, &png_of("another", 4)).await;
    assert_eq!(
        (status, field(&answer, "refused")),
        (422, Some("upload.quota")),
        "{answer}"
    );
    let at = format!("/v2/uploads/{hash}");
    let (status, _, _) = http(&base, "DELETE", &at, Some(soul.reveal()), b"").await;
    assert_eq!(status, 401, "a Soul's token removes nothing");
    let (status, _, body) = http(&base, "DELETE", &at, Some(creator.reveal()), b"").await;
    let removed = String::from_utf8(body).unwrap();
    println!("removed: {removed}");
    assert_eq!(status, 200, "{removed}");
    assert_eq!(field(&removed, "removed"), Some(hash.as_str()));
    assert!(
        removed.contains("\"files\":0,") && removed.contains("caches"),
        "{removed}"
    );
    assert!(!dir.join("held").join(&hash).exists(), "the file is gone");
    let (status, _, body) = http(&base, "DELETE", &at, Some(creator.reveal()), b"").await;
    assert_eq!(status, 404);
    assert_eq!(
        field(&String::from_utf8(body).unwrap(), "refused"),
        Some("upload.unknown")
    );
    let (status, answer) = send(&base, &creator, &png_of("another", 4)).await;
    assert_eq!(status, 200, "the quota is free again: {answer}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #6471 (the read): a helper's token (`/v2/creator-helper`) is a creator's actor, but neither lists nor removes.
#[tokio::test(flavor = "multi_thread")]
async fn a6471_a_helper_neither_lists_nor_removes_uploads() {
    let (base, creator, _, dir) = gateway("helper", true).await;
    let (status, answer) = send(&base, &creator, &png("the creator's")).await;
    assert_eq!(status, 200, "{answer}");
    let hash = field(&answer, "hash").unwrap().to_owned();
    let (status, _, body) = http(
        &base,
        "POST",
        "/v2/creator-helper",
        Some(creator.reveal()),
        b"",
    )
    .await;
    let minted = String::from_utf8(body).unwrap();
    assert_eq!(status, 200, "{minted}");
    let helper = field(&minted, "token").unwrap().to_owned();
    let (status, _, _) = http(&base, "GET", "/v2/uploads", Some(&helper), b"").await;
    assert_eq!(status, 401, "a helper lists nothing");
    let at = format!("/v2/uploads/{hash}");
    let (status, _, body) = http(&base, "DELETE", &at, Some(&helper), b"").await;
    assert_eq!(status, 401, "a helper removes nothing");
    assert_eq!(
        field(&String::from_utf8(body).unwrap(), "refused"),
        Some("token.refused")
    );
    assert!(dir.join("held").join(&hash).is_file(), "kept");
    let (status, _, _) = http(&base, "GET", "/v2/uploads", Some(creator.reveal()), b"").await;
    assert_eq!(status, 200, "the creator's own token lists");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #6471 (the read): removals while uploads are in flight. Every upload is kept (none loses its `.part` to a
/// removal's count) and the quota counts exactly the files the folder holds.
#[tokio::test(flavor = "multi_thread")]
async fn a6471_uploads_in_flight_during_removals_are_kept_and_counted() {
    let (base, creator, _, dir) = gateway("in-flight", true).await;
    let mut first = Vec::new();
    for k in 0..12u8 {
        let (status, answer) = send(&base, &creator, &png_of("first", 10 + k)).await;
        assert_eq!(status, 200, "{answer}");
        first.push(field(&answer, "hash").unwrap().to_owned());
    }
    let mut tasks = Vec::new();
    for (k, hash) in first.iter().enumerate() {
        let (b, c, at) = (
            base.clone(),
            creator.reveal().to_owned(),
            format!("/v2/uploads/{hash}"),
        );
        tasks.push(tokio::spawn(async move {
            let (status, _, body) = http(&b, "DELETE", &at, Some(&c), b"").await;
            (status, String::from_utf8(body).unwrap())
        }));
        let (b, c) = (base.clone(), creator.reveal().to_owned());
        let file = png_of("second", 100 + k as u8);
        tasks.push(tokio::spawn(async move {
            let (status, _, body) = http(&b, "POST", PATH, Some(&c), &file).await;
            (status, String::from_utf8(body).unwrap())
        }));
    }
    for t in tasks {
        let (status, answer) = t.await.unwrap();
        assert_eq!(status, 200, "{answer}");
    }
    let (_, _, body) = http(&base, "GET", "/v2/uploads", Some(creator.reveal()), b"").await;
    let list = String::from_utf8(body).unwrap();
    let on_disk: Vec<_> = std::fs::read_dir(dir.join("held"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    assert_eq!(
        on_disk.len(),
        12,
        "the second twelve, no part files: {on_disk:?}"
    );
    assert!(
        list.contains("\"files\":12,"),
        "counted as the folder holds: {list}"
    );
    for h in &first {
        assert!(!list.contains(h.as_str()), "{h} removed: {list}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_world_s_byte_limit_holds_across_a_restart() {
    let first = png("the first picture");
    // The picture as sent is the whole quota (#6471 counts a body's length before its check; it keeps fewer bytes).
    let small = limits_of(&["--uploads-most-bytes", &first.len().to_string()]);
    let (base, creator, _, dir) = gateway_with("restart", false, |u| u.with_limits(small)).await;
    let (status, answer) = send(&base, &creator, &first).await;
    assert_eq!(status, 200, "{answer}");

    // Started again on the same folder: the count is what the folder holds, and the limit holds.
    let (base, creator, _) = gateway_in(&dir, false, |u| {
        assert_eq!(u.used().count, 1, "counted from the folder");
        u.with_limits(small)
    })
    .await;
    let (status, answer) = send(&base, &creator, &png_of("a second picture", 7)).await;
    println!("after a restart: {status} {answer}");
    assert_eq!(status, 422, "{answer}");
    assert_eq!(field(&answer, "refused"), Some("upload.quota"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_file_sent_twice_counts_once() {
    let one = limits_of(&["--uploads-most-files", "1"]);
    let (base, creator, _, dir) = gateway_with("twice", false, |u| u.with_limits(one)).await;
    let file = png("one picture");
    for n in 1..=2 {
        let (status, answer) = send(&base, &creator, &file).await;
        assert_eq!(status, 200, "send {n}: {answer}");
    }
    // The world's one file is counted: a second one is over.
    let (status, answer) = send(&base, &creator, &png_of("another picture", 9)).await;
    assert_eq!(status, 422, "{answer}");
    assert_eq!(field(&answer, "refused"), Some("upload.quota"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_s_part_file_is_removed_at_start_and_nothing_else_is_touched() {
    let dir = std::env::temp_dir().join(format!("gatewayd-uploads-part-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("held")).unwrap();
    let hash = format!("1220{}", "ab".repeat(32));
    std::fs::write(dir.join(format!("{hash}.part")), b"half a file").unwrap();
    std::fs::write(dir.join("held").join(format!("{hash}.part")), b"half").unwrap();
    std::fs::write(dir.join("held").join(&hash), b"a held file").unwrap();
    std::fs::write(dir.join("notes.txt"), b"not an upload").unwrap();
    let up = Uploads::open(&dir, checker(), false).unwrap();
    assert!(!dir.join(format!("{hash}.part")).exists(), "removed");
    assert!(
        !dir.join("held").join(format!("{hash}.part")).exists(),
        "removed"
    );
    assert!(dir.join("notes.txt").is_file(), "not an upload: left alone");
    assert_eq!(
        up.used(),
        WorldLimits {
            count: 1,
            bytes: 11
        },
        "only the hash-named file counts"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
