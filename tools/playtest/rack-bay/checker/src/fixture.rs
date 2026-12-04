//! Pre-join geometry of committed creator placements. No creator policy or staging search.
use super::*;
use sim::ground::scene::{self, Solid};

type R<T> = Result<T, String>;

fn geometry(
    _tree: &replica::tree::Tree,
    _ground: Id,
    _stocks: &[Id],
    _footprint: &[[i64; 2]; 4],
    _approaches: &[(J, J)],
) -> R<()> {
    Ok(())
}

pub fn check(_input: &J) -> J {
    obj(vec![("proved", J::Bool(false)), ("unproved", text("fixture preparation not implemented"))])
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
