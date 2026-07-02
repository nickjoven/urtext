//! `serde` round-trip for the public types canon.d consumes.
//!
//! Gated on the `serde` feature so the default build stays serde-free
//! (the wasm demo carries no JSON layer).

#![cfg(feature = "serde")]

use urtext::{regions, Floor, Region, RegionKind};

#[test]
fn floor_round_trips_through_json() {
    for f in [Floor::F0, Floor::F1, Floor::F2] {
        let s = serde_json::to_string(&f).unwrap();
        let back: Floor = serde_json::from_str(&s).unwrap();
        assert_eq!(f, back);
    }
}

#[test]
fn region_kind_round_trips_through_json() {
    let kinds = [
        RegionKind::Frontmatter,
        RegionKind::Heading,
        RegionKind::Prose,
        RegionKind::ListItem,
        RegionKind::Blockquote,
        RegionKind::Table,
        RegionKind::FencedCode,
        RegionKind::IndentedCode,
        RegionKind::MathDisplay,
        RegionKind::MathInline,
        RegionKind::Number,
        RegionKind::Quantity,
        RegionKind::ThematicBreak,
    ];
    for k in kinds {
        let s = serde_json::to_string(&k).unwrap();
        let back: RegionKind = serde_json::from_str(&s).unwrap();
        assert_eq!(k, back);
    }
}

#[test]
fn region_round_trips_through_json() {
    let r = Region {
        kind: RegionKind::Quantity,
        floor: Floor::F2,
        text: "0.86σ".into(),
    };
    let s = serde_json::to_string(&r).unwrap();
    let back: Region = serde_json::from_str(&s).unwrap();
    assert_eq!(r, back);
}

#[test]
fn regions_output_round_trips_through_json() {
    let doc = "The mass is 125.1 GeV with 0.86 σ deviation.\n";
    let rs = regions(doc);
    let s = serde_json::to_string(&rs).unwrap();
    let back: Vec<Region> = serde_json::from_str(&s).unwrap();
    assert_eq!(rs, back);
}
