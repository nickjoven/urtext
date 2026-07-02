//! `Config` — the caller-side F2 unit-allowlist extension surface.
//!
//! Two invariants worth pinning:
//!  1. `Config::default()` is byte-identical to `regions(input)` — the extension
//!     surface must never change the *default* canonicalization, or every
//!     downstream CID moves.
//!  2. An extra unit adds coverage without displacing a built-in of the same
//!     spelling — a caller who redeclares `GeV` sees `GeV` (built-in wins on tie).

use urtext::{regions, regions_with, Config, Floor, RegionKind};

fn quantity_texts(rs: &[urtext::Region]) -> Vec<String> {
    rs.iter()
        .filter(|r| matches!(r.kind, RegionKind::Quantity))
        .map(|r| r.text.clone())
        .collect()
}

#[test]
fn default_config_matches_regions_exactly() {
    // Any document mix; the default config is the promise.
    let doc = "\
The mass is 125.1 GeV with 0.86 σ deviation.

- 3/2 ratio
- 500 kJ energy budget
- 250 parts per million impurity

At 8.192 nm we see 42 ppb.
";
    assert_eq!(regions(doc), regions_with(doc, &Config::default()));
}

#[test]
fn extra_unit_is_recognized_as_quantity() {
    // "kJ" is not in the built-in allowlist — the default parses `500` as a bare
    // Number and leaves `kJ` in prose. With Config, it promotes to Quantity.
    let doc = "The budget is 500 kJ.\n";

    let default = regions(doc);
    assert!(!quantity_texts(&default).iter().any(|q| q == "500 kJ"));

    let cfg = Config::new().with_extra_unit("kJ");
    let extended = regions_with(doc, &cfg);
    assert!(quantity_texts(&extended).iter().any(|q| q == "500 kJ"),
        "expected `500 kJ` to be a Quantity under an extended Config; got {:?}",
        quantity_texts(&extended));
}

#[test]
fn extras_compose_with_built_ins() {
    // GeV stays built-in; kJ arrives from the extension; both should type as
    // Quantity in one pass.
    let doc = "125.1 GeV in one path; 500 kJ in the other.\n";
    let cfg = Config::new().with_extra_units(["kJ".to_string()]);
    let qs = quantity_texts(&regions_with(doc, &cfg));
    assert!(qs.iter().any(|q| q == "125.1 GeV"), "built-in GeV lost: {:?}", qs);
    assert!(qs.iter().any(|q| q == "500 kJ"), "extra kJ missing: {:?}", qs);
}

#[test]
fn extra_unit_shares_boundary_rules_with_built_ins() {
    // `kJ` as an extra must NOT match inside `kJoule` — the boundary check
    // applies uniformly.
    let doc = "500 kJoule of prose, not a quantity.\n";
    let cfg = Config::new().with_extra_unit("kJ");
    let qs = quantity_texts(&regions_with(doc, &cfg));
    assert!(!qs.iter().any(|q| q.contains("kJ")),
        "kJ must not match inside kJoule; got {:?}", qs);
}

#[test]
fn extra_unit_prefers_longer_match() {
    // Two extras — a short and a long one — resolve greedy by length, same as
    // built-ins do for `GeV` vs `eV`.
    let doc = "10 XYZ and 10 XY separately.\n";
    let cfg = Config::new().with_extra_units(["XY", "XYZ"]);
    let qs = quantity_texts(&regions_with(doc, &cfg));
    assert!(qs.iter().any(|q| q == "10 XYZ"), "XYZ should win the longer match: {:?}", qs);
    assert!(qs.iter().any(|q| q == "10 XY"), "XY should still match when isolated: {:?}", qs);
}

#[test]
fn duplicating_a_built_in_is_harmless() {
    // Redeclaring `GeV` as an extra doesn't break anything — the built-in wins
    // the tie and the output is byte-identical to the default's Quantity text.
    let doc = "125.1 GeV signal.\n";
    let cfg = Config::new().with_extra_unit("GeV");
    assert_eq!(regions(doc), regions_with(doc, &cfg));
}

#[test]
fn empty_extra_string_is_ignored() {
    // An empty token would never match anything (zero-length) — we treat it as
    // a no-op rather than panicking, so an accidental `""` at the config-build
    // site doesn't corrupt output.
    let doc = "10 σ signal.\n";
    let cfg = Config::new().with_extra_unit("");
    assert_eq!(regions(doc), regions_with(doc, &cfg));
}

#[test]
fn config_extra_units_readback() {
    let cfg = Config::new().with_extra_units(["kJ", "Bq"]).with_extra_unit("au");
    let seen: Vec<&str> = cfg.extra_units().iter().map(String::as_str).collect();
    assert_eq!(seen, vec!["kJ", "Bq", "au"]);
}

#[test]
fn extra_units_do_not_affect_normalize_bytes() {
    // The byte-level canonical form (normalize) must NOT depend on Config —
    // that would break content-addressing. regions_with is what shifts.
    let doc = "500 kJ budget.\n";
    assert_eq!(urtext::normalize(doc), urtext::normalize(doc));
    // (Trivial, but the invariant deserves an assertion: even with a config,
    // the normalize path can't take one, so there's no way to make it drift.)
    let cfg = Config::new().with_extra_unit("kJ");
    let with_extras = regions_with(doc, &cfg);
    let without = regions(doc);
    assert_eq!(
        with_extras.iter().find(|r| r.floor == Floor::F0).map(|r| &r.text),
        without.iter().find(|r| r.floor == Floor::F0).map(|r| &r.text),
        "F0 regions must be identical regardless of Config"
    );
}
