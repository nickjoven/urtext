//! Quotient-test vocabulary — the floor spec, expressed as tests.
//!
//! COURSE.md: every act of ingest is one act repeated — *choose a quotient*.
//! Pick the equivalence class, emit its representative, declare which
//! distinctions never matter again. A quotient is an equivalence relation, and
//! an equivalence relation has exactly four observable statements. These macros
//! are those four statements, and nothing else is needed to pin a floor:
//!
//! | macro | statement | what it asserts about the quotient |
//! |---|---|---|
//! | `canon!(F, a => r)` | `C_F(a) == r` **and** `C_F(r) == r` | `r` is the class representative, and a fixed point |
//! | `merge!(F, a, b)` | `C_F(a) == C_F(b)` | `a` and `b` fall in one class (a noise class collapses) |
//! | `split!(F, a, b)` | `C_F(a) != C_F(b)` | `a` and `b` stay distinct (refuse-to-merge) |
//! | `idem!(F, a)` | `C_F(C_F(a)) == C_F(a)` | the representative is a fixed point |
//!
//! The **floor is a literal argument**, not prose in a design doc — it selects
//! the canonicalizer `C_F` (see `canon_at!`). A claim like `split!(F3, …)` that
//! quietly holds is a test failure, not an unchecked English sentence. Adding a
//! floor is adding one arm to `canon_at!`; the four shapes are then free.
//!
//! Two floors carry a whole-string canonicalizer today:
//! - **F1** prose — `normalize`: the canonical content bytes of a document.
//! - **F3** rational — `Rat::parse(_).reduced_string()`: the exact reduced form.
//!
//! Region typing gets its own shape, `region!`, because at that floor the
//! canonical form of a region *is the pair* `(floor, text)` — COURSE.md: "the
//! region map becomes part of the canonical form." Its representative is richer
//! than a byte string, so it reads `region!(input, Kind @ Floor => text)`. The
//! F2→F3 handoff gets `lift!` / `no_lift!`: a `Number` region either has an
//! exact rational above it or, honestly, does not.

/// Internal: apply a floor's canonicalizer to a string, yielding its canonical
/// bytes as a `String`. The floor token is the only thing that varies between
/// arms; this is the one place a floor is bound to its canonicalizer.
macro_rules! canon_at {
    (F1, $x:expr) => {
        $crate::normalize(&$x)
    };
    (F3, $x:expr) => {
        $crate::Rat::parse(&$x)
            .expect(concat!("F3 canonicalizer: not an exact-rational form: ", stringify!($x)))
            .reduced_string()
    };
}

/// `C_F(a) == r`, and `C_F(r) == r`. The representative *and* its fixed-point
/// law in one statement — re-canonicalizing a canonical form is a no-op.
macro_rules! canon {
    ($floor:ident, $a:expr => $r:expr) => {{
        let repr = canon_at!($floor, $a);
        assert_eq!(
            repr, $r,
            "{}", concat!(stringify!($floor), " canonical form of ", stringify!($a))
        );
        assert_eq!(
            canon_at!($floor, repr), repr,
            "{}", concat!(stringify!($floor), " canonical form is not a fixed point")
        );
    }};
}

/// `C_F(a) == C_F(b)`: `a` and `b` land in one class. A noise class collapsing.
macro_rules! merge {
    ($floor:ident, $a:expr, $b:expr) => {
        assert_eq!(
            canon_at!($floor, $a), canon_at!($floor, $b),
            "{}", concat!(
                "expected ", stringify!($a), " and ", stringify!($b),
                " to merge at ", stringify!($floor)
            )
        );
    };
}

/// `C_F(a) != C_F(b)`: `a` and `b` stay distinct. Refuse-to-merge — the dual of
/// `merge!`, and the floor is exactly the line between the two.
macro_rules! split {
    ($floor:ident, $a:expr, $b:expr) => {
        assert_ne!(
            canon_at!($floor, $a), canon_at!($floor, $b),
            "{}", concat!(
                "expected ", stringify!($a), " and ", stringify!($b),
                " to stay distinct at ", stringify!($floor)
            )
        );
    };
}

/// `C_F(C_F(a)) == C_F(a)`: the representative is a fixed point. Returns the
/// canonical form for callers that want to inspect it.
macro_rules! idem {
    ($floor:ident, $a:expr) => {{
        let once = canon_at!($floor, $a);
        assert_eq!(
            canon_at!($floor, once), once,
            "{}", concat!(stringify!($floor), " not idempotent for ", stringify!($a))
        );
        once
    }};
}

/// Region typing: the first region of `Kind` has canonical form `(Floor, text)`.
/// `region!(input, Heading @ F1 => "# Title")`.
macro_rules! region {
    ($input:expr, $kind:ident @ $floor:ident => $text:expr) => {{
        let rs = $crate::regions($input);
        let r = rs
            .iter()
            .find(|r| r.kind == $crate::RegionKind::$kind)
            .expect(concat!("no ", stringify!($kind), " region in ", stringify!($input)));
        assert_eq!(
            r.floor, $crate::Floor::$floor,
            concat!(stringify!($kind), " should reach ", stringify!($floor))
        );
        assert_eq!(r.text, $text, concat!(stringify!($kind), " canonical text"));
    }};
}

/// F2→F3 handoff: the first `Kind` region lifts to an exact rational whose
/// reduced form is `reduced`. The F2 text is left untouched (F2 spells, F3
/// reduces); the macro returns it so a caller can assert that separately.
macro_rules! lift {
    ($input:expr, $kind:ident => $reduced:expr) => {{
        let rs = $crate::regions($input);
        let r = rs
            .iter()
            .find(|r| r.kind == $crate::RegionKind::$kind)
            .expect(concat!("no ", stringify!($kind), " region in ", stringify!($input)));
        let rat = $crate::to_rational(r).expect("region should lift to an F3 rational");
        assert_eq!(rat.reduced_string(), $reduced, "F3 reduced form");
        // Bind before yielding so a caller that ignores the F2 text (it only
        // wanted the lift checked) does not trip an unused-value warning.
        let f2_text = r.text.clone();
        f2_text
    }};
}

/// The refusal dual of `lift!`: the first `Kind` region has no F3 rational above
/// it (an approximate value, or a floor that does not rationalize here).
macro_rules! no_lift {
    ($input:expr, $kind:ident) => {{
        let rs = $crate::regions($input);
        let r = rs
            .iter()
            .find(|r| r.kind == $crate::RegionKind::$kind)
            .expect(concat!("no ", stringify!($kind), " region in ", stringify!($input)));
        assert_eq!(
            $crate::to_rational(r),
            None,
            concat!(stringify!($kind), " must not lift to F3")
        );
    }};
}
