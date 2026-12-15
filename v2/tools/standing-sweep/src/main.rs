//! `standing-sweep <facts.json> --name <world> [--kinds <dir>]` (from `v2/`): the world's standing sweep as JSON on
//! standard output ([`standing_sweep::sweep`]); `--kinds` the entries' folder (default `../content/kinds`); `--seats-in
//! <root>[,<root>…]` adds the seats and beds in those roots, each with the classes that rise from it.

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
            "usage: standing-sweep <facts.json> --name <world> [--kinds <dir>] [--seats-in <root>,…]"
        );
        std::process::exit(2);
    };
    let name = opt("--name").unwrap_or_else(|| facts.clone());
    let run = || -> Result<String, String> {
        let text = std::fs::read_to_string(facts).map_err(|e| format!("{facts}: {e}"))?;
        let mut kinds = Vec::new();
        let dir = opt("--kinds").unwrap_or_else(|| "../content/kinds".into());
        standing_sweep::read_entries(std::path::Path::new(&dir), &mut kinds)
            .map_err(|e| format!("{dir}: {e}"))?;
        let seats: Vec<String> = opt("--seats-in")
            .map(|s| s.split(',').map(str::to_owned).collect())
            .unwrap_or_default();
        Ok(standing_sweep::sweep_with(&name, &text, kinds, &seats)?.to_json())
    };
    match run() {
        Ok(t) => print!("{t}"),
        Err(e) => {
            eprintln!("standing-sweep: {e}");
            std::process::exit(1);
        }
    }
}
