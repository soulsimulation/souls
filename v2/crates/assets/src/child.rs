//! The check in a child process (G6, #2747), so one bad file can only end its own process. The child is the
//! `assets-check` program of this crate: it reads the file on its standard input, takes the limits on its command
//! line, and writes one line of JSON (the result and its peak memory) and then the stripped bytes.
//!
//! - **Memory:** the child counts every allocation and refuses any past its bound, which ends it (portable and exact).
//!   On Linux the parent also sets the child's address-space limit, a second wall.
//! - **Time:** the bound is the child's whole life, from its start until its output closes: the parent waits at most
//!   that long, then kills the child, and an answer that closed later is refused however soon the parent looked
//!   (#7078). On Linux the child's CPU limit is set too.
//!
//! Either way the file is refused, `upload.check-limit`; nothing a file does reaches the parent.
//!
//! **Walkable tops (#5916)** are measured by the same program in its tops mode ([`Checker::tops`]: `assets-check tops
//! <memory> <most bytes> [<fit x, y, z as f64 bits>]`), under the same bounds: past them, `tops.limit`.

use crate::check::{Checked, Format, Limits, Refused};
use crate::tops::{Row, Tops};
use replica::ids::{Hash, Purpose};
use replica::rules::json::{self, Value as Json};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The child's memory bound by default: the largest allowed file needs a small part of it.
pub const MEMORY: u64 = 128 << 20;
/// The child's time bound by default.
pub const TIME: Duration = Duration::from_secs(5);

/// Every code the check gives, so the child's text maps back to one.
pub const CODES: [&str; 14] = [
    "upload.empty",
    "upload.size",
    "upload.format",
    "upload.invalid",
    "upload.image-invalid",
    "upload.image-format",
    "upload.image-size",
    "upload.external-resource",
    "upload.triangle-budget",
    "upload.texture-side",
    "upload.texture-count",
    "upload.texture-pixels",
    "upload.too-complex",
    "upload.compressed-mesh",
];

/// The first argument that puts `assets-check` in its tops mode.
pub const TOPS_MODE: &str = "tops";
/// A tops measurement the child did not finish within its bounds (or whose answer did not read).
pub const TOPS_LIMIT: &str = "tops.limit";
/// Every code the tops mode gives, so the child's text maps back to one.
pub const TOPS_CODES: [&str; 5] = [
    "tops.invalid",
    "tops.unsupported",
    "tops.too-large",
    "tops.too-many-cells",
    TOPS_LIMIT,
];

/// How to run the check: the `assets-check` program, the file's limits and the process's bounds.
#[derive(Clone, Debug)]
pub struct Checker {
    pub program: PathBuf,
    pub limits: Limits,
    pub memory: u64,
    pub time: Duration,
}

/// One run: the result, and the child's peak memory in bytes when it reported one.
#[derive(Clone, Debug)]
pub struct Ran {
    pub result: Result<Checked, Refused>,
    pub peak: Option<u64>,
}

fn limit_hit(detail: String) -> Ran {
    Ran {
        result: Err(Refused {
            code: "upload.check-limit",
            measured: None,
            limit: None,
            detail,
        }),
        peak: None,
    }
}

impl Checker {
    pub fn new(program: impl Into<PathBuf>) -> Checker {
        Checker {
            program: program.into(),
            limits: Limits::default(),
            memory: MEMORY,
            time: TIME,
        }
    }

    /// Checks `file` in a child process (see the module's notes).
    pub fn check(&self, file: &[u8]) -> Ran {
        if file.is_empty() || file.len() as u64 > self.limits.bytes {
            // Refused on its length alone, before any byte is read; no child is needed.
            return Ran {
                result: crate::check::check(file, &self.limits),
                peak: None,
            };
        }
        let mut args = self.limits.to_args();
        args.push(self.memory.to_string());
        match self.run(&args, file) {
            Ok(out) => read_answer(&out)
                .unwrap_or_else(|| limit_hit("the check's answer did not read".into())),
            Err(detail) => limit_hit(detail),
        }
    }

    /// The walkable tops of `glb` fitted to `fit` (`crate::tops::measure`), measured in a child process under the same
    /// bounds as the check, so a model that would run long or grow large ends only the child: refused
    /// [`TOPS_LIMIT`]. A file over the check's byte limit is refused `tops.too-large` without a child.
    pub fn tops(&self, glb: &[u8], fit: Option<[f64; 3]>) -> Result<Tops, Refused> {
        if glb.len() as u64 > self.limits.bytes {
            return Err(Refused {
                code: "tops.too-large",
                measured: Some(glb.len() as u64),
                limit: Some(self.limits.bytes),
                detail: "bytes".into(),
            });
        }
        let mut args = vec![
            TOPS_MODE.to_owned(),
            self.memory.to_string(),
            self.limits.bytes.to_string(),
        ];
        // Each side as its bits, so the child fits to the very same box.
        args.extend(fit.iter().flatten().map(|v| v.to_bits().to_string()));
        let limit = |detail: String| Refused {
            code: TOPS_LIMIT,
            measured: None,
            limit: None,
            detail,
        };
        let out = self.run(&args, glb).map_err(limit)?;
        read_tops(&out).unwrap_or_else(|| Err(limit("the tops answer did not read".into())))
    }

    /// Runs the child with `args`, `input` on its standard input, under the memory and time bounds: its whole
    /// output, or why it gave none.
    #[allow(clippy::disallowed_methods)] // The time bound is wall time on a child process; no world reads it (K7).
    fn run(&self, args: &[String], input: &[u8]) -> Result<Vec<u8>, String> {
        let mut cmd = Command::new(&self.program);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            let (memory, secs) = (self.memory, self.time.as_secs().max(1));
            // SAFETY: setrlimit is async-signal-safe and touches only the child between fork and exec.
            unsafe {
                cmd.pre_exec(move || {
                    let set = |what, n: u64| {
                        let r = libc::rlimit {
                            rlim_cur: n as libc::rlim_t,
                            rlim_max: n as libc::rlim_t,
                        };
                        libc::setrlimit(what, &r)
                    };
                    // Address space: the counted bound plus room for the program's own mapping.
                    set(libc::RLIMIT_AS, memory * 2 + (64 << 20));
                    set(libc::RLIMIT_CPU, secs);
                    Ok(())
                });
            }
        }
        let started = Instant::now();
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("the check did not start: {e}"))?;
        let mut stdin = child.stdin.take().expect("piped");
        let mut stdout = child.stdout.take().expect("piped");
        let input = input.to_vec();
        std::thread::spawn(move || {
            // A child that ends early closes its end; that is its answer, not an error here.
            let _ = stdin.write_all(&input);
        });
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stdout.read_to_end(&mut out);
            // When the output closed, so a parent that looks late cannot take an answer that came past the bound.
            let _ = tx.send((out, started.elapsed()));
        });
        // The child closes its output when it ends, or when it is killed below.
        let out = match rx.recv_timeout(self.time.saturating_sub(started.elapsed())) {
            Ok((out, took)) if took <= self.time => out,
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("the check ran past {} ms", self.time.as_millis()));
            }
        };
        let status = child.wait();
        if !status.as_ref().is_ok_and(|s| s.success()) {
            return Err(format!(
                "the check ended without an answer ({status:?}): over {} bytes of memory or broken",
                self.memory
            ));
        }
        Ok(out)
    }
}

/// The child's answer: a line of JSON, then the stripped bytes.
pub fn write_answer(
    out: &mut impl Write,
    result: &Result<Checked, Refused>,
    peak: u64,
) -> std::io::Result<()> {
    let n = |x: u64| Json::Int(x as i128);
    let opt = |x: Option<u64>| x.map_or(Json::Null, n);
    let line = match result {
        Ok(c) => Json::Obj(vec![
            ("ok".into(), Json::Bool(true)),
            ("format".into(), Json::s(c.format.name())),
            ("triangles".into(), n(c.triangles)),
            ("textures".into(), n(c.textures)),
            ("side".into(), n(c.side)),
            ("pixels".into(), n(c.pixels)),
            ("stripped".into(), n(c.stripped)),
            (
                "text".into(),
                Json::Arr(c.text.iter().map(|t| Json::s(t)).collect()),
            ),
            ("peak".into(), n(peak)),
        ]),
        Err(r) => Json::Obj(vec![
            ("ok".into(), Json::Bool(false)),
            ("code".into(), Json::s(r.code)),
            ("measured".into(), opt(r.measured)),
            ("limit".into(), opt(r.limit)),
            ("detail".into(), Json::s(&r.detail)),
            ("peak".into(), n(peak)),
        ]),
    };
    out.write_all(line.to_json().as_bytes())?;
    out.write_all(b"\n")?;
    if let Ok(c) = result {
        out.write_all(&c.bytes)?;
    }
    out.flush()
}

fn read_answer(out: &[u8]) -> Option<Ran> {
    let nl = out.iter().position(|&b| b == b'\n')?;
    let line = json::parse(std::str::from_utf8(&out[..nl]).ok()?).ok()?;
    let num = |k: &str| match line.get(k) {
        Some(Json::Int(x)) => u64::try_from(*x).ok(),
        _ => None,
    };
    let peak = num("peak");
    let result = if line.get("ok")?.truthy() {
        let bytes = out[nl + 1..].to_vec();
        Ok(Checked {
            format: Format::from_name(line.get("format")?.str()?)?,
            hash: Hash::of(Purpose::Upload, &bytes),
            bytes,
            triangles: num("triangles")?,
            textures: num("textures")?,
            side: num("side")?,
            pixels: num("pixels")?,
            stripped: num("stripped")?,
            text: line
                .get("text")?
                .arr()?
                .iter()
                .filter_map(|t| t.str().map(str::to_owned))
                .collect(),
        })
    } else {
        let code = line.get("code")?.str()?;
        Err(Refused {
            code: CODES.iter().find(|c| **c == code)?,
            measured: num("measured"),
            limit: num("limit"),
            detail: line.get("detail")?.str()?.to_owned(),
        })
    };
    Some(Ran { result, peak })
}

/// The tops mode's answer: one line of JSON, `{"ok": true, "floors": [[top, x0, z0, x1, z1], ..], "higher": [..]}`
/// or the refusal as the check writes one.
pub fn write_tops(out: &mut impl Write, result: &Result<Tops, Refused>) -> std::io::Result<()> {
    let n = |x: i64| Json::Int(i128::from(x));
    let rows = |rs: &[Row]| {
        Json::Arr(
            rs.iter()
                .map(|r| {
                    Json::Arr(vec![
                        n(r.top_mm),
                        n(r.lo_mm[0]),
                        n(r.lo_mm[1]),
                        n(r.hi_mm[0]),
                        n(r.hi_mm[1]),
                    ])
                })
                .collect(),
        )
    };
    let opt = |x: Option<u64>| x.map_or(Json::Null, |x| Json::Int(i128::from(x)));
    let line = match result {
        Ok(t) => Json::Obj(vec![
            ("ok".into(), Json::Bool(true)),
            ("floors".into(), rows(&t.floors)),
            ("higher".into(), rows(&t.higher)),
        ]),
        Err(r) => Json::Obj(vec![
            ("ok".into(), Json::Bool(false)),
            ("code".into(), Json::s(r.code)),
            ("measured".into(), opt(r.measured)),
            ("limit".into(), opt(r.limit)),
            ("detail".into(), Json::s(&r.detail)),
        ]),
    };
    out.write_all(line.to_json().as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()
}

fn read_tops(out: &[u8]) -> Option<Result<Tops, Refused>> {
    let nl = out.iter().position(|&b| b == b'\n')?;
    let line = json::parse(std::str::from_utf8(&out[..nl]).ok()?).ok()?;
    if !line.get("ok")?.truthy() {
        let code = line.get("code")?.str()?;
        let num = |k: &str| match line.get(k) {
            Some(Json::Int(x)) => u64::try_from(*x).ok(),
            _ => None,
        };
        return Some(Err(Refused {
            code: TOPS_CODES.iter().find(|c| **c == code)?,
            measured: num("measured"),
            limit: num("limit"),
            detail: line.get("detail")?.str()?.to_owned(),
        }));
    }
    let rows = |k: &str| -> Option<Vec<Row>> {
        line.get(k)?
            .arr()?
            .iter()
            .map(|r| {
                let v: Vec<i64> = r
                    .arr()?
                    .iter()
                    .map(|x| match x {
                        Json::Int(i) => i64::try_from(*i).ok(),
                        _ => None,
                    })
                    .collect::<Option<_>>()?;
                let [top_mm, x0, z0, x1, z1] = v[..] else {
                    return None;
                };
                Some(Row {
                    top_mm,
                    lo_mm: [x0, z0],
                    hi_mm: [x1, z1],
                })
            })
            .collect()
    };
    Some(crate::tops::capped(Tops {
        floors: rows("floors")?,
        higher: rows("higher")?,
    }))
}
