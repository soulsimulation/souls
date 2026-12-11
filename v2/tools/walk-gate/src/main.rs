//! `walk-gate <facts.json> --name <template> [--entry <x>,<z>] [--kinds <dir>]` (from `v2/`): the template's walk
//! report as JSON on standard output ([`walk_gate::walk`]). `--entry` is the world's entry in metres (default the
//! origin, as `worldd serve` takes a world with none); `--kinds` the entries' folder (default `../content/kinds`).

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| {
        a.iter()
            .position(|x| x == k)
            .and_then(|i| a.get(i + 1))
            .cloned()
    };
    let Some(facts) = a.first().filter(|f| !f.starts_with("--")) else {
        eprintln!(
            "usage: walk-gate <facts.json> --name <template> [--entry <x>,<z>] [--kinds <dir>]"
        );
        std::process::exit(2);
    };
    let name = opt("--name").unwrap_or_else(|| facts.clone());
    let entry = opt("--entry").map_or(Ok(replica::pose::Vec3::ZERO), |e| {
        let v: Vec<f64> = e.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        match v[..] {
            [x, z] => Ok(replica::pose::Vec3::new(
                (x * 1e6) as i64,
                0,
                (z * 1e6) as i64,
            )),
            _ => Err(format!("--entry {e}: want <x>,<z> in metres")),
        }
    });
    let run = || -> Result<String, String> {
        let entry = entry?;
        let text = std::fs::read_to_string(facts).map_err(|e| format!("{facts}: {e}"))?;
        let mut kinds = Vec::new();
        let dir = opt("--kinds").unwrap_or_else(|| "../content/kinds".into());
        walk_gate::read_entries(std::path::Path::new(&dir), &mut kinds)
            .map_err(|e| format!("{dir}: {e}"))?;
        Ok(walk_gate::walk(&name, &text, kinds, entry)?.to_json())
    };
    match run() {
        Ok(t) => print!("{t}"),
        Err(e) => {
            eprintln!("walk-gate: {e}");
            std::process::exit(1);
        }
    }
}
