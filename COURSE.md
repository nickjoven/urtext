# COURSE.md — from canonical prose to the mechanical core

urtext v0 answers one question — *what are this document's content bytes?* —
and answers it mechanically for exactly one kind of content: prose formatting
(noise classes N1–N9). The course is to grow **how much of the content that
answer covers mechanically**, without ever changing the question.

**North-star metric: the mechanization ratio** — the fraction of content whose
canonical form is decided by a *domain canonicalizer* rather than by
formatting rules alone. Every point of that ratio deletes a class of
translation failure outright (false merge, false split, modality stripping,
correlated misreading) rather than mitigating it.

The layer discipline is permanent: urtext never proves, seals, stores, or
attests. It parses content to known structure and labels each region with the
**floor** it reached. Truth lives upstairs.

## Floors

A floor is the degree of mechanical commitment a region's bytes carry — the
certainty its canonicalization permits, and not one bit more. Floors are
declared in the canonical form itself, so a reader never has to guess.

| floor | meaning | byte-equality means |
|---|---|---|
| **F0** verbatim | unrecognized content (N1–N3 only) | same bytes, nothing more |
| **F1** prose | today's v0: N1–N9 collapsed | same prose modulo formatting |
| **F2** syntactic | notation tokenized + rendered canonically (numbers, units, expressions: operator synonyms, spacing, parenthesization) | same expression *as written* |
| **F3** canonical | a domain canonicalizer applied: reduced rational, SI-base + dimension vector, expanded sorted monomials, ROBDD | **domain equality, decided** |
| **F4** certificate-ready | a checkable obligation: formal statement + required method (proof term to check, ε-bound + method + seed to re-run) | same obligation; truth = the witness layer discharging it |

The calculator case, in floor terms: **arithmetic** reaches F3 outright
(exact rationals; floats never pass F2 — they carry declared precision, they
don't bind). **Algebra** reaches F3 where canonical forms exist (polynomials)
and F4 where only *checking* is mechanical. **Geometry** floors at
F4 — constructive certificates or ε-bounded simulation — "proven to the
degree of certainty the floor permits," with the floor written down, never
inflated. A region that can't climb stays low honestly; a low floor is a
coverage fact, not a failure.

## The known structure connecting floors

Domains connect by embeddings — the lattice:

```
arithmetic ↪ algebra            (constants are 0-degree polynomials)
algebra    ↪ geometry           (coordinatization)
arithmetic ↪ quantity ↪ world   (units: number → dimensioned value → attestation)
```

Cross-domain comparison is licensed at the **meet** of two regions' floors —
an F3-arithmetic value and an F3-polynomial compare inside algebra; either
compared against a measurement drops to the attestation boundary, where the
witness layer's exact-σ machinery takes over. The lattice is **versioned data
in this repo**, not a convention readers improvise.

## Units of work

1. **Region typing.** Documents parse to typed regions — prose · math-display
   · math-inline · number · unit-bearing quantity · table — and the region map
   becomes part of the canonical form. (Makes the F1/F2 boundary explicit;
   v0's verbatim regions are the degenerate version of this.)
2. **F2 numerics + units notation** — the corpus's densest mechanical content.
3. **F3 arithmetic** — exact rationals; refuse-to-round is law.
4. **F3 units** — SI base + dimension vector (the lbf≠N catch moves to parse
   time).
5. **F3 algebra** — polynomial canonical form; fingerprint obligations emitted
   for the witness layer.
6. **F4 obligations** — a stable schema for "checkable statement + required
   method," handed upstairs.
7. **The lattice file** — embeddings as versioned data; meet computation for
   cross-floor reads.

Forever out of scope: proving, sealing, storing, attesting, deciding truth.
One layer, one question.

## Commitment, from both sides of the bytes

Abstracting away the transformations, every step of ingest — CRLF→LF up
through monomial sorting — is one act repeated: **choose a quotient**. Pick
the equivalence class, emit its representative, and thereby declare which
distinctions will never matter again. The floor names the quotient. Ingest
commitment is conservative and monotone — never claim a higher floor than the
canonicalizer decides — and its characteristic error, collapsing a real
distinction, is unrecoverable in the bytes; that is why raw bytes stay
reachable in the sidecar and floor-lifting is a *new* translation linked by
lineage, never an edit.

The read side never sees transformations at all. It sees bytes + floor, and
commitment there is a **reliance license**: byte-identity may be trusted as
semantic identity exactly up to the floor, and must be treated as
interpretation beyond it. The read-side error is floor inflation — treating F1
prose equality as F3 domain equality. Cross-domain reads rely at the meet.

Same line, signed from both sides: ingest commits by *discarding* variance
downward; read commits by *relying* on the distinctions that survived.
