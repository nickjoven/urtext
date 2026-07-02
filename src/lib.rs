//! urtext — the canonical content form for prose documents.
//!
//! **Contract: content in → bytes out.** `normalize` is a pure function from
//! document text to canonical bytes. Same content, same bytes — regardless of
//! editor, wrap width, line endings, or trailing-whitespace habits. It is
//! deterministic, idempotent (`normalize(normalize(x)) == normalize(x)`), and
//! takes *no metadata*: path, author, timestamp, and position cannot influence
//! the output because the signature gives them no way in. Those travel beside
//! the bytes, in whatever layer wants them (canon.d projections, ket
//! snapshots) — never inside them.
//!
//! This crate deliberately does **not** hash (the substrate's job), does not
//! extract claims (the structurer's job), and does not store (the CAS's job).
//! It answers exactly one question: *what are this document's content bytes?*
//!
//! ## Noise classes
//!
//! Variance collapsed by normalization. Everything not listed is content and
//! passes through verbatim.
//!
//! | class | variance | canonical form |
//! |---|---|---|
//! | N1 | Unicode encoding forms | NFC |
//! | N2 | CRLF / CR line endings | LF |
//! | N3 | trailing whitespace | stripped (hard break → `\`) |
//! | N4 | blank-line runs, leading/trailing blanks | one separator; single final LF |
//! | N5 | hard-wrapped paragraphs | one line per paragraph |
//! | N6 | setext headings, trailing `#`, `#`-spacing | ATX, `# text` |
//! | N7 | `*` / `+` bullets, `1)` ordered delimiters | `-`, `1.` |
//! | N8 | thematic-break variants (`***`, `_ _ _`, …) | `---` |
//! | N9 | fence char/length variants | ` ``` ` (longer only if content requires) |
//!
//! Verbatim regions — never reflowed, N3 only: YAML frontmatter, fenced code,
//! indented code, `$$` math blocks, tables, blockquotes. Whitespace inside
//! inline code spans is likewise preserved.

use unicode_normalization::UnicodeNormalization;

// The floor spec as a test framework: `merge! / split! / canon! / idem!` plus
// `region! / lift!`, floor as a literal. Declared before the modules that use
// it so its macros are in textual scope for both `rat`'s and this crate's
// tests. Test-only; nothing here ships in a release build.
#[cfg(test)]
#[macro_use]
mod qtest;

mod rat;
pub use rat::{Rat, RatError};

/// Errors from byte-level entry points.
#[derive(Debug)]
pub enum Error {
    /// Input was not valid UTF-8.
    NotUtf8,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotUtf8 => write!(f, "input is not valid UTF-8"),
        }
    }
}

impl std::error::Error for Error {}

/// Normalize raw bytes: UTF-8 is required, never guessed.
pub fn normalize_bytes(input: &[u8]) -> Result<Vec<u8>, Error> {
    let text = std::str::from_utf8(input).map_err(|_| Error::NotUtf8)?;
    Ok(normalize(text).into_bytes())
}

/// Is this document already in canonical form?
pub fn is_canonical(input: &str) -> bool {
    normalize(input) == input
}

/// The pure function: document text → canonical text.
pub fn normalize(input: &str) -> String {
    // N1 + N2 first, so the block parser sees one representation.
    let text: String = input.nfc().collect::<String>().replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.lines().collect();

    let mut out: Vec<String> = Vec::new(); // canonical lines, blocks separated by ""
    let mut i = 0;

    // YAML frontmatter: only at line 0, only if closed. Verbatim.
    if lines.first().map(|l| l.trim_end()) == Some("---") {
        if let Some(end) = lines[1..]
            .iter()
            .position(|l| matches!(l.trim_end(), "---" | "..."))
        {
            for line in &lines[..=end + 1] {
                out.push(line.trim_end().to_string());
            }
            i = end + 2;
        }
    }

    let mut para: Vec<String> = Vec::new(); // pending paragraph segments (hard breaks split segments)
    let mut saw_blank = false; // blank line since the last emitted block?

    macro_rules! flush_para {
        () => {
            if !para.is_empty() {
                let segs: Vec<String> = para
                    .iter()
                    .map(|s| collapse_inline(s.trim_end_matches(HARD_BREAK_SENTINEL)))
                    .collect();
                push_block(&mut out, &segs.join(" \\\n"));
                para.clear();
            }
        };
    }

    while i < lines.len() {
        let line = lines[i];
        let stripped = line.trim_end();

        // Blank line: ends any open paragraph. (N4: separators are reconstructed.)
        if stripped.is_empty() {
            flush_para!();
            saw_blank = true;
            i += 1;
            continue;
        }
        let was_separated = saw_blank;
        saw_blank = false;

        // Setext underline closing an open paragraph → ATX heading (N6).
        if !para.is_empty() {
            let t = stripped.trim_start();
            if !t.is_empty() && (t.chars().all(|c| c == '=') || t.chars().all(|c| c == '-')) {
                let level = if t.starts_with('=') { "#" } else { "##" };
                let text = para.join(" "); // a setext heading has no hard breaks
                para.clear();
                push_block(&mut out, &format!("{level} {}", collapse_inline(&text)));
                i += 1;
                continue;
            }
        }

        // Fenced code (N9): verbatim through the close fence.
        if let Some((indent, ch, len, info)) = fence_open(stripped) {
            flush_para!();
            let mut body: Vec<&str> = Vec::new();
            let mut j = i + 1;
            while j < lines.len() && !fence_close(lines[j].trim_end(), ch, len) {
                body.push(lines[j]);
                j += 1;
            }
            // Canonical fence: backticks, shortest length the content allows.
            let mut flen = 3;
            for b in &body {
                let run = leading_run(b.trim_start(), '`');
                if run >= flen {
                    flen = run + 1;
                }
            }
            let fence: String = "`".repeat(flen);
            push_block_start(&mut out);
            out.push(format!("{}{}{}", " ".repeat(indent), fence, info));
            for b in body {
                out.push(b.trim_end().to_string());
            }
            out.push(format!("{}{}", " ".repeat(indent), fence));
            i = if j < lines.len() { j + 1 } else { j };
            continue;
        }

        // $$ math block: verbatim through the closing $$.
        if stripped.trim_start().starts_with("$$") {
            flush_para!();
            push_block_start(&mut out);
            out.push(stripped.to_string());
            // One-line $$ ... $$ closes itself.
            let body = stripped.trim_start();
            if !(body.len() > 2 && body[2..].contains("$$")) {
                let mut j = i + 1;
                while j < lines.len() {
                    out.push(lines[j].trim_end().to_string());
                    if lines[j].trim_end().trim_start().ends_with("$$") {
                        break;
                    }
                    j += 1;
                }
                i = (j + 1).min(lines.len());
                continue;
            }
            i += 1;
            continue;
        }

        // Indented code (4 spaces / tab) — only block-initial, as in CommonMark
        // (a lazily-continued paragraph line may be indented and is not code).
        if para.is_empty() && is_indented_code(line) {
            flush_para!();
            push_block_start(&mut out);
            let mut j = i;
            let mut pending_blanks = 0usize;
            while j < lines.len() {
                let l = lines[j];
                if l.trim_end().is_empty() {
                    pending_blanks += 1;
                    j += 1;
                    continue;
                }
                if !is_indented_code(l) {
                    break;
                }
                for _ in 0..pending_blanks {
                    out.push(String::new());
                }
                pending_blanks = 0;
                out.push(l.trim_end().to_string());
                j += 1;
            }
            i = j;
            continue;
        }

        // ATX heading (N6): `#  text ##` → `# text`.
        if let Some((level, text)) = atx_heading(stripped) {
            flush_para!();
            push_block(&mut out, &format!("{} {}", "#".repeat(level), collapse_inline(text)));
            i += 1;
            continue;
        }

        // Thematic break (N8). `---` after a paragraph was setext, handled above.
        if is_thematic_break(stripped) {
            flush_para!();
            push_block(&mut out, "---");
            i += 1;
            continue;
        }

        // Table rows: verbatim (cell padding is alignment, but reflowing rows
        // is lossy in ways prose reflow is not — conservative).
        if stripped.trim_start().starts_with('|') {
            flush_para!();
            push_block_start(&mut out);
            while i < lines.len() && lines[i].trim_end().trim_start().starts_with('|') {
                out.push(lines[i].trim_end().to_string());
                i += 1;
            }
            continue;
        }

        // Blockquote: verbatim, N3 only (conservative).
        if stripped.trim_start().starts_with('>') {
            flush_para!();
            push_block_start(&mut out);
            while i < lines.len() && lines[i].trim_end().trim_start().starts_with('>') {
                out.push(lines[i].trim_end().to_string());
                i += 1;
            }
            continue;
        }

        // List item (N7): marker normalized, continuation lines reflowed in.
        if let Some((indent, marker, rest)) = list_marker(line) {
            flush_para!();
            let mut item = vec![rest.to_string()];
            let mut j = i + 1;
            while j < lines.len() {
                let l = lines[j];
                let s = l.trim_end();
                if s.is_empty()
                    || list_marker(l).is_some()
                    || atx_heading(s).is_some()
                    || fence_open(s).is_some()
                    || is_thematic_break(s)
                    || s.trim_start().starts_with('>')
                    || s.trim_start().starts_with('|')
                {
                    break;
                }
                item.push(s.trim_start().to_string());
                j += 1;
            }
            let joined = collapse_inline(&item.join(" "));
            push_block_continuing(
                &mut out,
                &format!("{}{} {}", " ".repeat(indent), marker, joined),
                was_separated,
            );
            i = j;
            continue;
        }

        // Paragraph line (N5): accumulate; hard breaks split segments.
        let had_hard_break = line.ends_with("  ") || stripped.ends_with('\\');
        let content = stripped.trim_start_matches(' ').trim_end_matches('\\').trim_end();
        match para.last_mut() {
            Some(seg) if !seg.ends_with(HARD_BREAK_SENTINEL) => {
                seg.push(' ');
                seg.push_str(content);
            }
            _ => para.push(content.to_string()),
        }
        if had_hard_break {
            // Mark segment closed; the sentinel is stripped at flush.
            para.last_mut().unwrap().push_str(HARD_BREAK_SENTINEL);
        }
        i += 1;
    }
    flush_para!();

    if out.is_empty() {
        return String::new();
    }
    let mut result = out.join("\n");
    result.push('\n');
    result
}

/// Private sentinel marking a closed (hard-broken) paragraph segment.
const HARD_BREAK_SENTINEL: &str = "\u{0}";

/// Open a new block: blank separator if anything precedes.
fn push_block_start(out: &mut Vec<String>) {
    if !out.is_empty() {
        out.push(String::new());
    }
}

fn push_block(out: &mut Vec<String>, block: &str) {
    push_block_start(out);
    for l in block.split('\n') {
        out.push(l.to_string());
    }
}

/// Push a block that may sit flush against a previous line of the same kind:
/// consecutive list items form one list — unless the source separated them
/// with a blank line, which is preserved (it changes list tightness).
fn push_block_continuing(out: &mut Vec<String>, line: &str, separated: bool) {
    let prev_is_item = out
        .last()
        .map(|l| list_marker(l).is_some())
        .unwrap_or(false);
    if !prev_is_item || separated {
        push_block_start(out);
    }
    out.push(line.to_string());
}

/// Collapse whitespace runs to single spaces — except inside inline code
/// spans, whose interiors are content (CommonMark: a span opened by a run of
/// N backticks closes only at the next run of exactly N).
fn collapse_inline(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut outp = String::with_capacity(s.len());
    let mut i = 0;
    let mut pending_space = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '`' {
            let open = run_len(&chars, i, '`');
            if let Some(close) = find_run(&chars, i + open, '`', open) {
                if pending_space && !outp.is_empty() {
                    outp.push(' ');
                }
                pending_space = false;
                outp.extend(&chars[i..close + open]);
                i = close + open;
                continue;
            }
        }
        if c.is_whitespace() {
            pending_space = true;
            i += 1;
            continue;
        }
        if pending_space && !outp.is_empty() {
            outp.push(' ');
        }
        pending_space = false;
        outp.push(c);
        i += 1;
    }
    outp
}

fn run_len(chars: &[char], at: usize, ch: char) -> usize {
    chars[at..].iter().take_while(|&&c| c == ch).count()
}

/// Find the start of the next run of *exactly* `n` `ch`s at or after `from`.
fn find_run(chars: &[char], from: usize, ch: char, n: usize) -> Option<usize> {
    let mut i = from;
    while i < chars.len() {
        if chars[i] == ch {
            let len = run_len(chars, i, ch);
            if len == n {
                return Some(i);
            }
            i += len;
        } else {
            i += 1;
        }
    }
    None
}

fn leading_run(s: &str, ch: char) -> usize {
    s.chars().take_while(|&c| c == ch).count()
}

/// `(indent, fence_char, fence_len, info_string)` if this line opens a fence.
fn fence_open(line: &str) -> Option<(usize, char, usize, String)> {
    let indent = line.len() - line.trim_start().len();
    if indent >= 4 {
        return None;
    }
    let t = line.trim_start();
    for ch in ['`', '~'] {
        let len = leading_run(t, ch);
        if len >= 3 {
            let info = t[len..].trim().to_string();
            // CommonMark: backtick-fence info strings cannot contain backticks.
            if ch == '`' && info.contains('`') {
                return None;
            }
            return Some((indent, ch, len, info));
        }
    }
    None
}

fn fence_close(line: &str, ch: char, len: usize) -> bool {
    let t = line.trim_start();
    let run = leading_run(t, ch);
    run >= len && t[run..].trim().is_empty()
}

fn is_indented_code(line: &str) -> bool {
    line.starts_with("    ") || line.starts_with('\t')
}

fn atx_heading(line: &str) -> Option<(usize, &str)> {
    let hashes = leading_run(line, '#');
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &line[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    Some((hashes, rest.trim().trim_end_matches('#').trim_end()))
}

fn is_thematic_break(line: &str) -> bool {
    let t = line.trim();
    let mut counts = [0usize; 3];
    for c in t.chars() {
        match c {
            '-' => counts[0] += 1,
            '*' => counts[1] += 1,
            '_' => counts[2] += 1,
            ' ' => {}
            _ => return false,
        }
    }
    counts.iter().filter(|&&n| n > 0).count() == 1 && counts.iter().sum::<usize>() >= 3
}

/// `(indent, canonical_marker, rest)` if this line is a list item.
fn list_marker(line: &str) -> Option<(usize, String, &str)> {
    let indent = line.len() - line.trim_start().len();
    if indent >= 4 {
        return None; // indented code territory
    }
    let t = &line[indent..];
    if let Some(rest) = t.strip_prefix("- ").or(t.strip_prefix("* ")).or(t.strip_prefix("+ ")) {
        // A thematic break like `* * *` is not a list item.
        if is_thematic_break(line) {
            return None;
        }
        return Some((indent, "-".to_string(), rest.trim_start()));
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits <= 9 {
        let after = &t[digits..];
        if (after.starts_with(". ") || after.starts_with(") ")) && after.len() > 2 {
            return Some((indent, format!("{}.", &t[..digits]), after[2..].trim_start()));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Region typing (COURSE.md Unit 1) + F2 syntactic numerics/units (Unit 2).
//
// Additive analysis layered alongside `normalize`. `regions` does not change
// canonical bytes: it normalizes first, then parses the canonical text into
// typed regions, each labelled with the floor it reached.
// ---------------------------------------------------------------------------

/// The degree of mechanical commitment a region's canonical form carries.
///
/// - `F0` verbatim: unrecognized content; same bytes, nothing more.
/// - `F1` prose: N1–N9 collapsed; same prose modulo formatting.
/// - `F2` syntactic: notation tokenized and rendered canonically (numbers,
///   units) without evaluation; same expression as written.
///
/// Higher floors (F3 domain-canonical, F4 certificate-ready) are not produced
/// by this crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Floor {
    F0,
    F1,
    F2,
}

/// The structural kind of a region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RegionKind {
    /// YAML frontmatter block. Verbatim (F0).
    Frontmatter,
    /// ATX heading line. F1.
    Heading,
    /// Paragraph prose between numeric/quantity spans. F1.
    Prose,
    /// One list item (marker + reflowed text). F1.
    ListItem,
    /// Blockquote block. Verbatim (F0).
    Blockquote,
    /// Pipe-table block. Verbatim (F0).
    Table,
    /// Fenced code block, fences included. Verbatim (F0).
    FencedCode,
    /// Indented (4-space / tab) code block. Verbatim (F0).
    IndentedCode,
    /// `$$ … $$` display-math block. Verbatim (F0).
    MathDisplay,
    /// `$ … $` inline-math span. Verbatim (F0).
    MathInline,
    /// A bare number: integer, decimal, ratio, or scientific. F2.
    Number,
    /// A number immediately followed by a recognized unit. F2.
    Quantity,
    /// A `---` thematic break. F1.
    ThematicBreak,
}

/// A typed slice of a document with the floor its canonicalization reached.
///
/// `text` holds the canonical form at the region's floor: for F0/F1 regions it
/// is the verbatim/prose canonical text; for F2 `Number`/`Quantity` regions it
/// is the syntactically canonical rendering of the token.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Region {
    pub kind: RegionKind,
    pub floor: Floor,
    pub text: String,
}

/// Caller-supplied knobs for region typing.
///
/// The default `regions(input)` uses [`Config::default`] — the built-in
/// F2 unit allowlist, no extensions. A domain-specific corpus that needs extra
/// unit tokens (`kJ`, `Bq`, `au`, `M_sun`, ...) constructs its own `Config`
/// and calls [`regions_with`]. Extensions add to the built-in set; they cannot
/// remove or override it, so a document canonicalized under any `Config` is a
/// *super*set of what the default recognizes — the default's F2 tokens still
/// parse identically.
#[derive(Debug, Clone, Default)]
pub struct Config {
    extra_units: Vec<String>,
}

impl Config {
    /// A config with no extensions — identical behavior to [`regions`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one unit token to the F2 allowlist. Must be a single unbroken token
    /// (no internal whitespace); token-boundary rules are the same as the
    /// built-in units. Duplicates and re-declaring a built-in are harmless.
    pub fn with_extra_unit(mut self, unit: impl Into<String>) -> Self {
        self.extra_units.push(unit.into());
        self
    }

    /// Add several unit tokens at once. See [`with_extra_unit`](Self::with_extra_unit).
    pub fn with_extra_units<I, S>(mut self, units: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.extra_units.extend(units.into_iter().map(Into::into));
        self
    }

    /// Read-only view of the caller-supplied unit tokens.
    pub fn extra_units(&self) -> &[String] {
        &self.extra_units
    }
}

/// Parse a document into typed regions, each labelled with its floor.
///
/// Runs `normalize` first so the parser operates on one representation, then
/// re-parses the canonical text block by block. Block kinds reuse the same
/// detectors as `normalize`. Within prose-floor blocks (`Prose`, `Heading`,
/// `ListItem`) numeric and unit-bearing spans are split out as F2 `Number` /
/// `Quantity` regions; surrounding text stays `Prose` at F1.
///
/// Does not change canonical bytes: concatenating region texts is not promised
/// to reproduce `normalize`'s output (F2 tokens may be respelled, prose is
/// split). The byte contract lives in `normalize`.
pub fn regions(input: &str) -> Vec<Region> {
    regions_with(input, &Config::default())
}

/// Parse a document into typed regions using a caller-supplied [`Config`].
///
/// `regions(input)` is `regions_with(input, &Config::default())`. The only
/// customization today is [`Config::with_extra_unit`], which extends the F2
/// unit allowlist; the byte-level canonicalization ([`normalize`]) is not
/// configurable — it must stay a pure function of input for content-addressing
/// to hold.
pub fn regions_with(input: &str, cfg: &Config) -> Vec<Region> {
    let canonical = normalize(input);
    let lines: Vec<&str> = canonical.lines().collect();
    let mut out: Vec<Region> = Vec::new();
    let mut i = 0;

    // Frontmatter: only at line 0, only if closed.
    if lines.first() == Some(&"---") {
        if let Some(end) = lines[1..]
            .iter()
            .position(|l| matches!(*l, "---" | "..."))
        {
            let block = lines[..=end + 1].join("\n");
            out.push(Region { kind: RegionKind::Frontmatter, floor: Floor::F0, text: block });
            i = end + 2;
        }
    }

    while i < lines.len() {
        let line = lines[i];
        if line.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code: verbatim through the close fence.
        if let Some((_, ch, len, _)) = fence_open(line) {
            let mut j = i + 1;
            while j < lines.len() && !fence_close(lines[j], ch, len) {
                j += 1;
            }
            let last = (j + 1).min(lines.len());
            let block = lines[i..last].join("\n");
            out.push(Region { kind: RegionKind::FencedCode, floor: Floor::F0, text: block });
            i = last;
            continue;
        }

        // $$ display math: verbatim through the close.
        if line.trim_start().starts_with("$$") {
            let body = line.trim_start();
            let one_line = body.len() > 2 && body[2..].contains("$$");
            let mut j = i;
            if !one_line {
                j = i + 1;
                while j < lines.len() {
                    if lines[j].trim_end().ends_with("$$") {
                        break;
                    }
                    j += 1;
                }
            }
            let last = (j + 1).min(lines.len());
            let block = lines[i..last].join("\n");
            out.push(Region { kind: RegionKind::MathDisplay, floor: Floor::F0, text: block });
            i = last;
            continue;
        }

        // Indented code.
        if is_indented_code(line) {
            let mut j = i;
            while j < lines.len() && (lines[j].is_empty() || is_indented_code(lines[j])) {
                j += 1;
            }
            // Trim trailing blanks pulled into the run.
            while j > i + 1 && lines[j - 1].is_empty() {
                j -= 1;
            }
            let block = lines[i..j].join("\n");
            out.push(Region { kind: RegionKind::IndentedCode, floor: Floor::F0, text: block });
            i = j;
            continue;
        }

        // ATX heading.
        if let Some((level, text)) = atx_heading(line) {
            let head = format!("{} {}", "#".repeat(level), text);
            out.push(Region { kind: RegionKind::Heading, floor: Floor::F1, text: head });
            scan_prose(&mut out, text, cfg);
            i += 1;
            continue;
        }

        // Thematic break.
        if line == "---" {
            out.push(Region { kind: RegionKind::ThematicBreak, floor: Floor::F1, text: "---".into() });
            i += 1;
            continue;
        }

        // Table.
        if line.trim_start().starts_with('|') {
            let mut j = i;
            while j < lines.len() && lines[j].trim_start().starts_with('|') {
                j += 1;
            }
            let block = lines[i..j].join("\n");
            out.push(Region { kind: RegionKind::Table, floor: Floor::F0, text: block });
            i = j;
            continue;
        }

        // Blockquote.
        if line.trim_start().starts_with('>') {
            let mut j = i;
            while j < lines.len() && lines[j].trim_start().starts_with('>') {
                j += 1;
            }
            let block = lines[i..j].join("\n");
            out.push(Region { kind: RegionKind::Blockquote, floor: Floor::F0, text: block });
            i = j;
            continue;
        }

        // List item (single canonical line; hard breaks keep it on one block).
        if let Some((_, marker, rest)) = list_marker(line) {
            let item = format!("{} {}", marker, rest);
            out.push(Region { kind: RegionKind::ListItem, floor: Floor::F1, text: item });
            scan_prose(&mut out, rest, cfg);
            i += 1;
            continue;
        }

        // Paragraph: gather canonical lines until a blank or a block boundary.
        let mut j = i;
        while j < lines.len() {
            let l = lines[j];
            if l.is_empty()
                || fence_open(l).is_some()
                || l.trim_start().starts_with("$$")
                || atx_heading(l).is_some()
                || l == "---"
                || l.trim_start().starts_with('|')
                || l.trim_start().starts_with('>')
                || list_marker(l).is_some()
                || is_indented_code(l)
            {
                break;
            }
            j += 1;
        }
        let para = lines[i..j].join("\n");
        scan_prose(&mut out, &para, cfg);
        i = j;
    }

    out
}

/// Split prose text into `Prose` (F1) regions interleaved with the F2
/// `Number` / `Quantity` / `MathInline` regions found inside it.
fn scan_prose(out: &mut Vec<Region>, text: &str, cfg: &Config) {
    let chars: Vec<char> = text.chars().collect();
    let mut pos = 0;
    let mut prose_start = 0;

    let flush = |out: &mut Vec<Region>, chars: &[char], from: usize, to: usize| {
        if to > from {
            let s: String = chars[from..to].iter().collect();
            if !s.trim().is_empty() {
                out.push(Region { kind: RegionKind::Prose, floor: Floor::F1, text: s });
            }
        }
    };

    while pos < chars.len() {
        // Skip inline code spans verbatim — their interior is content.
        if chars[pos] == '`' {
            let open = run_len(&chars, pos, '`');
            if let Some(close) = find_run(&chars, pos + open, '`', open) {
                pos = close + open;
                continue;
            }
        }
        // Inline math `$ … $`: verbatim F2-opaque region (MathInline, F0).
        if chars[pos] == '$' && run_len(&chars, pos, '$') == 1 {
            if let Some(close) = find_inline_math_close(&chars, pos + 1) {
                flush(out, &chars, prose_start, pos);
                let s: String = chars[pos..=close].iter().collect();
                out.push(Region { kind: RegionKind::MathInline, floor: Floor::F0, text: s });
                pos = close + 1;
                prose_start = pos;
                continue;
            }
        }

        // A numeric token must start at a token boundary.
        if is_numeric_start(&chars, pos) {
            if let Some((end, region)) = parse_numeric(&chars, pos, cfg) {
                flush(out, &chars, prose_start, pos);
                out.push(region);
                pos = end;
                prose_start = pos;
                continue;
            }
        }
        pos += 1;
    }
    flush(out, &chars, prose_start, chars.len());
}

/// Closing `$` of an inline-math span at or after `from`, if any (same line).
fn find_inline_math_close(chars: &[char], from: usize) -> Option<usize> {
    let mut i = from;
    while i < chars.len() {
        if chars[i] == '$' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// True if a numeric token may begin at `at`: a digit (or leading `~`/`-`/`+`
/// sign or `≈` immediately before a digit), and the preceding char is a token
/// boundary — not an identifier char, so `q_2`, `b_1`, `F_n`, `Z_6` are
/// excluded (those are symbols, not numbers).
fn is_numeric_start(chars: &[char], at: usize) -> bool {
    // Preceding char must not bind the digit into an identifier.
    if at > 0 {
        let p = chars[at - 1];
        if p.is_alphanumeric() || p == '_' {
            return false;
        }
    }
    let c = chars[at];
    if c.is_ascii_digit() {
        return true;
    }
    // Leading approx/sign prefixes count only if a digit follows.
    if matches!(c, '~' | '≈') {
        return chars.get(at + 1).is_some_and(|d| d.is_ascii_digit())
            || (matches!(chars.get(at + 1), Some('-') | Some('+'))
                && chars.get(at + 2).is_some_and(|d| d.is_ascii_digit()));
    }
    false
}

/// Parse a numeric token starting at `start`. Returns the end index (exclusive)
/// and the F2 region. Recognizes: optional `~`/`≈` approximation marker,
/// optional sign, integer/decimal mantissa, optional scientific exponent
/// (`e`/`E`), and an optional `/` ratio of two such numbers. After the number,
/// an optional recognized unit promotes the region to `Quantity`.
fn parse_numeric(chars: &[char], start: usize, cfg: &Config) -> Option<(usize, Region)> {
    let mut i = start;
    let mut approx = false;
    if matches!(chars.get(i), Some('~') | Some('≈')) {
        approx = true;
        i += 1;
    }
    let (num_end, num) = parse_number_body(chars, i)?;
    i = num_end;

    // Ratio: `a/b` with no surrounding spaces, both numeric.
    let mut rendered = num;
    if chars.get(i) == Some(&'/') {
        if let Some((den_end, den)) = parse_number_body(chars, i + 1) {
            rendered = format!("{}/{}", rendered, den);
            i = den_end;
        }
    }

    // Optional unit: at most one space, then a recognized unit token.
    let after_num = i;
    let mut had_space = false;
    if chars.get(i) == Some(&' ') {
        had_space = true;
        i += 1;
    }
    if let Some((unit_end, unit)) = parse_unit(chars, i, cfg.extra_units()) {
        let body = if approx { format!("~{}", rendered) } else { rendered };
        let text = format!("{} {}", body, unit);
        return Some((unit_end, Region { kind: RegionKind::Quantity, floor: Floor::F2, text }));
    }
    // No unit: roll back any consumed space.
    if had_space {
        i = after_num;
    }

    let text = if approx { format!("~{}", rendered) } else { rendered };
    Some((i, Region { kind: RegionKind::Number, floor: Floor::F2, text }))
}

/// Parse a single number body (no sign-as-approx, no ratio): optional sign,
/// digits, optional `.` fraction, optional `e`/`E` exponent. Returns the end
/// index and the canonical spelling (lowercase `e`, sign kept). Requires at
/// least one digit. Rejects a trailing bare `.` (sentence period).
fn parse_number_body(chars: &[char], start: usize) -> Option<(usize, String)> {
    let mut i = start;
    let mut s = String::new();
    if matches!(chars.get(i), Some('-') | Some('+')) {
        s.push(chars[i]);
        i += 1;
    }
    let int_start = i;
    while chars.get(i).is_some_and(|c| c.is_ascii_digit()) {
        s.push(chars[i]);
        i += 1;
    }
    let had_int = i > int_start;
    // Fraction.
    if chars.get(i) == Some(&'.') && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
        s.push('.');
        i += 1;
        while chars.get(i).is_some_and(|c| c.is_ascii_digit()) {
            s.push(chars[i]);
            i += 1;
        }
    } else if !had_int {
        return None;
    }
    // Exponent.
    if matches!(chars.get(i), Some('e') | Some('E')) {
        let mut k = i + 1;
        let mut exp = String::from("e");
        if matches!(chars.get(k), Some('-') | Some('+')) {
            exp.push(chars[k]);
            k += 1;
        }
        let exp_digits = k;
        while chars.get(k).is_some_and(|c| c.is_ascii_digit()) {
            exp.push(chars[k]);
            k += 1;
        }
        if k > exp_digits {
            s.push_str(&exp);
            i = k;
        }
    }
    Some((i, s))
}

/// Recognized unit tokens. Conservative: a fixed allowlist of SI/particle-
/// physics units and spelled-out per-fraction phrases seen in the corpus,
/// plus any caller-supplied `extra_units` (typically domain-specific tokens
/// like `kJ`, `Bq`, `au`). Returns the end index and the verbatim unit
/// spelling. A unit must end at a token boundary (not run into a following
/// identifier char). Multi-word phrases are not extensible in v0.
fn parse_unit(chars: &[char], start: usize, extra_units: &[String]) -> Option<(usize, String)> {
    // Multi-word spelled units first (longest match).
    const PHRASES: &[&str] = &["parts per billion", "parts per million", "parts per trillion"];
    let tail: String = chars[start..].iter().collect();
    for p in PHRASES {
        if tail.starts_with(p) && boundary_after(chars, start + p.chars().count()) {
            return Some((start + p.chars().count(), (*p).to_string()));
        }
    }
    // Single-token units. Order does not matter; match is anchored + bounded.
    const BUILT_IN: &[&str] = &[
        "σ", "ppb", "ppm", "ppt",
        "GeV", "MeV", "keV", "eV", "TeV",
        "GHz", "MHz", "kHz", "Hz",
        "km", "cm", "mm", "nm", "μm", "pm", "m",
        "kg", "mg", "μg", "ng", "g",
        "ms", "μs", "ns", "ps", "s",
        "K", "rad", "sr", "mol", "cd",
    ];
    // Greedy by length across built-in + extras. A caller-supplied token that
    // duplicates a built-in ties and loses (built-ins iterate first); a longer
    // extra beats a shorter built-in — the expected behavior for canon.d
    // adding, e.g., `keV` synonyms is *not* required and would be a bug.
    let mut best: Option<(usize, String)> = None;
    let mut try_unit = |u: &str| {
        let ulen = u.chars().count();
        if ulen == 0 {
            return;
        }
        let cand: String = chars[start..].iter().take(ulen).collect();
        if cand == u && boundary_after(chars, start + ulen) {
            if best.as_ref().is_none_or(|(_, b)| ulen > b.chars().count()) {
                best = Some((start + ulen, u.to_string()));
            }
        }
    };
    for u in BUILT_IN {
        try_unit(u);
    }
    for u in extra_units {
        try_unit(u);
    }
    best
}

/// True if index `at` is a token boundary: end of input, or a char that does
/// not continue a unit/identifier (so `m` in `metre` is not matched as `m`).
fn boundary_after(chars: &[char], at: usize) -> bool {
    match chars.get(at) {
        None => true,
        Some(c) => !(c.is_alphanumeric() || *c == '_'),
    }
}

// ---------------------------------------------------------------------------
// F2 → F3 handoff (COURSE.md Unit 3). Lifting a `Number` region to an exact
// rational is a new translation linked by lineage, not an edit: it reads the
// region's `text` and yields a `Rat` alongside, leaving the F2 spelling intact.
// ---------------------------------------------------------------------------

/// Lift a `Number` region to its exact F3 rational.
///
/// Returns `None` when the region is not a `Number` (e.g. `Quantity` — units
/// are a separate F3 unit, out of scope here), when the number is marked
/// approximate (a leading `~`/`≈`, which carries declared imprecision and does
/// not bind as an exact value), or when the text is not an exact-rational form
/// or overflows `i128`. Integers, decimals, scientific notation, and ratios all
/// lift; the exactness comes from `Rat::parse` (no float is constructed).
///
/// Does not mutate the region: the F2 `text` (the as-written spelling) stays;
/// the `Rat` is the additional F3 artifact.
pub fn to_rational(region: &Region) -> Option<Rat> {
    if region.kind != RegionKind::Number {
        return None;
    }
    let text = region.text.as_str();
    if text.starts_with('~') || text.starts_with('≈') {
        return None;
    }
    Rat::parse(text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- F1 prose: noise classes N1–N9 as quotient statements ---
    //
    // Each noise class is one shape: a `canon!` pins the representative (and,
    // for free, its fixed-point law), a `merge!` says two spellings collapse,
    // a `split!` says two stay distinct. The `F1` literal names the floor.

    #[test]
    fn n1_unicode_nfc() {
        // e + combining acute and precomposed é are one class; NFC is the rep.
        canon!(F1, "caf\u{0065}\u{0301}\n" => "café\n");
        merge!(F1, "caf\u{0065}\u{0301}\n", "caf\u{00e9}\n");
    }

    #[test]
    fn n2_n3_line_endings_and_trailing_ws() {
        // One trailing space is noise; two is a CommonMark hard break (→ `\`).
        canon!(F1, "alpha \r\nbeta\r" => "alpha beta\n");
        canon!(F1, "alpha  \r\nbeta\r" => "alpha \\\nbeta\n");
        // CRLF, CR, and LF line endings all collapse to one class.
        merge!(F1, "a\r\nb\r", "a\nb\n");
    }

    #[test]
    fn n4_blank_runs_and_edges() {
        canon!(F1, "\n\n\na\n\n\n\nb\n\n\n" => "a\n\nb\n");
        canon!(F1, "" => "");
    }

    #[test]
    fn n5_reflow_same_bytes_regardless_of_wrap() {
        // The point of N5: wrap width is not content. Narrow and wide merge.
        merge!(F1, "The quick\nbrown fox jumps\nover the lazy\ndog.\n",
                   "The quick brown fox jumps over the lazy dog.\n");
    }

    #[test]
    fn n5_hard_break_survives_reflow() {
        // A hard break is content, not wrap noise — it does *not* merge away.
        canon!(F1, "line one  \nline two\n" => "line one \\\nline two\n");
        split!(F1, "line one  \nline two\n", "line one\nline two\n");
    }

    #[test]
    fn n6_setext_becomes_atx() {
        canon!(F1, "Title\n=====\n\nSub\n---\n" => "# Title\n\n## Sub\n");
        canon!(F1, "##  Spaced   ##\n" => "## Spaced\n");
    }

    #[test]
    fn n7_bullets_and_ordered_delimiters() {
        canon!(F1, "* one\n+ two\n  wrapped\n- three\n\n1) first\n2. second\n"
            => "- one\n- two wrapped\n- three\n\n1. first\n2. second\n");
    }

    #[test]
    fn n8_thematic_breaks() {
        canon!(F1, "a\n\n***\n\n_ _ _\n" => "a\n\n---\n\n---\n");
    }

    #[test]
    fn n9_fences_normalize_but_content_is_verbatim() {
        canon!(F1, "~~~~rust\nlet x  =  1;   \n~~~~\n" => "```rust\nlet x  =  1;\n```\n");
    }

    // --- F1: verbatim regions — the canonical form is a fixed point of itself.
    // `canon!(F1, x => x)` is the honest way to say "already canonical": it
    // pins the output *and* proves idempotence in the same line.

    #[test]
    fn indented_code_is_never_reflowed() {
        let got = idem!(F1, "para\n\n    K = 0.86196052    (fit)\n    K_lep = 0.86196057\n\nafter\n");
        assert!(got.contains("    K = 0.86196052    (fit)\n    K_lep = 0.86196057"));
    }

    #[test]
    fn inline_code_interior_whitespace_is_content() {
        canon!(F1, "see `a  b`   and    text\n" => "see `a  b` and text\n");
    }

    #[test]
    fn unmatched_backtick_is_literal() {
        canon!(F1, "a ` b   c\n" => "a ` b c\n");
    }

    #[test]
    fn math_blocks_verbatim() {
        canon!(F1, "$$\n\\sum_i  x_i\n$$\n" => "$$\n\\sum_i  x_i\n$$\n");
    }

    #[test]
    fn frontmatter_verbatim() {
        canon!(F1, "---\nkey: value\n---\n\nBody text\nwrapped.\n"
            => "---\nkey: value\n---\n\nBody text wrapped.\n");
    }

    #[test]
    fn tables_and_quotes_verbatim_modulo_n3() {
        let got = idem!(F1, "| a | b |\n|---|---|\n| 1 | 2 |  \n\n> quoted\n> lines\n");
        assert!(got.contains("| 1 | 2 |\n"));
        assert!(got.contains("> quoted\n> lines\n"));
    }

    #[test]
    fn metadata_cannot_enter() {
        // Not a test of behavior — of the signature. The only input is content.
        let f: fn(&str) -> String = normalize;
        let _ = f;
    }

    // --- Region typing (Unit 1) + F2 numerics/units (Unit 2) ---

    fn kinds(rs: &[Region]) -> Vec<RegionKind> {
        rs.iter().map(|r| r.kind).collect()
    }

    fn first_of(rs: &[Region], k: RegionKind) -> &Region {
        rs.iter().find(|r| r.kind == k).expect("kind present")
    }

    #[test]
    fn region_math_display_is_verbatim_f0() {
        region!("before\n\n$$\n\\sum_i x_i\n$$\n\nafter\n", MathDisplay @ F0 => "$$\n\\sum_i x_i\n$$");
    }

    #[test]
    fn region_fenced_code_is_verbatim_f0() {
        region!("```rust\nlet x  =  1;\n```\n", FencedCode @ F0 => "```rust\nlet x  =  1;\n```");
    }

    #[test]
    fn region_indented_code_is_verbatim_f0() {
        region!("para\n\n    K = 0.86  (fit)\n\nafter\n", IndentedCode @ F0 => "    K = 0.86  (fit)");
    }

    #[test]
    fn region_frontmatter_table_blockquote_f0() {
        let doc = "---\nk: v\n---\n\n| a | b |\n|---|---|\n\n> q\n> r\n";
        region!(doc, Frontmatter @ F0 => "---\nk: v\n---");
        region!(doc, Table @ F0 => "| a | b |\n|---|---|");
        region!(doc, Blockquote @ F0 => "> q\n> r");
    }

    #[test]
    fn region_heading_is_f1() {
        region!("# Title text\n", Heading @ F1 => "# Title text");
    }

    #[test]
    fn region_prose_is_f1() {
        let rs = regions("just some prose with no numerals\n");
        assert_eq!(kinds(&rs), vec![RegionKind::Prose]);
        assert_eq!(rs[0].floor, Floor::F1);
    }

    #[test]
    fn region_thematic_break_is_f1() {
        region!("a\n\n---\n\nb\n", ThematicBreak @ F1 => "---");
    }

    #[test]
    fn f2_integer_decimal_scientific_numbers() {
        let rs = regions("values 246 and 0.594 and 2.06e-5 here\n");
        let nums: Vec<&str> = rs
            .iter()
            .filter(|r| r.kind == RegionKind::Number)
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(nums, vec!["246", "0.594", "2.06e-5"]);
        assert!(rs.iter().filter(|r| r.kind == RegionKind::Number).all(|r| r.floor == Floor::F2));
    }

    #[test]
    fn f2_ratio_number_not_reduced() {
        // F2 canonicalizes spelling only; it does not reduce (that is F3).
        region!("the ratio 13/19 appears\n", Number @ F2 => "13/19");
    }

    #[test]
    fn f2_scientific_exponent_canonical_lowercase_e() {
        region!("about 2.06E-5 total\n", Number @ F2 => "2.06e-5");
    }

    #[test]
    fn f2_quantity_sigma_with_space() {
        region!("consistent at 0.594 σ here\n", Quantity @ F2 => "0.594 σ");
    }

    #[test]
    fn f2_quantity_sigma_spacing_canonicalized() {
        // No space in source → one space in canonical form.
        region!("at 7.7σ tension\n", Quantity @ F2 => "7.7 σ");
    }

    #[test]
    fn f2_quantity_approx_and_spelled_unit() {
        region!("precision of ~22 parts per billion inherited\n",
            Quantity @ F2 => "~22 parts per billion");
    }

    #[test]
    fn f2_quantity_gev_preferred_over_ev() {
        let rs = regions("the 246 GeV scale and 246.22 GeV\n");
        let qs: Vec<&str> = rs
            .iter()
            .filter(|r| r.kind == RegionKind::Quantity)
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(qs, vec!["246 GeV", "246.22 GeV"]);
    }

    #[test]
    fn f2_does_not_treat_symbol_subscripts_as_numbers() {
        // q_2, b_1, Z_6, F_n: identifiers, not numeric tokens.
        let rs = regions("the symbol q_2 and b_1 and Z_6 are primitives\n");
        assert!(rs.iter().all(|r| r.kind != RegionKind::Number && r.kind != RegionKind::Quantity));
    }

    #[test]
    fn f2_sentence_period_not_swallowed() {
        region!("there are 4 phases.\n", Number @ F2 => "4");
    }

    #[test]
    fn f2_number_inside_inline_code_is_not_extracted() {
        let rs = regions("the value `m_2/m_1 = 13/19` holds\n");
        // No Number/Quantity: the span is opaque content.
        assert!(rs.iter().all(|r| r.kind != RegionKind::Number && r.kind != RegionKind::Quantity));
    }

    #[test]
    fn f2_inline_math_is_verbatim_f0() {
        region!("inline $x = 1/8$ math\n", MathInline @ F0 => "$x = 1/8$");
    }

    #[test]
    fn f2_numbers_in_list_item() {
        let rs = regions("- step value 0.594 σ\n");
        assert!(rs.iter().any(|r| r.kind == RegionKind::ListItem));
        assert_eq!(first_of(&rs, RegionKind::Quantity).text, "0.594 σ");
    }

    #[test]
    fn regions_does_not_panic_on_empty() {
        assert!(regions("").is_empty());
    }

    // --- F2 → F3 handoff (Unit 3): Number regions lift to exact Rats ---

    #[test]
    fn f3_lifts_number_region_to_reduced_rational() {
        // The lift reduces (13/19); the F2 text below it stays as written.
        let f2_text = lift!("the ratio 26/38 appears\n", Number => "13/19");
        assert_eq!(f2_text, "26/38");
    }

    #[test]
    fn f3_lift_does_not_mutate_f2_text() {
        // F3 is a *new* translation linked by lineage, never an edit: the F2
        // spelling survives the lift unchanged.
        let f2_text = lift!("value 24/40 here\n", Number => "3/5");
        assert_eq!(f2_text, "24/40");
    }

    #[test]
    fn f3_lifts_decimal_and_scientific_exactly() {
        let rs = regions("values 0.6842 and 2.06e-5 here\n");
        let nums: Vec<&Region> =
            rs.iter().filter(|r| r.kind == RegionKind::Number).collect();
        assert_eq!(to_rational(nums[0]).unwrap().reduced_string(), "3421/5000");
        assert_eq!(to_rational(nums[1]).unwrap().reduced_string(), "103/5000000");
    }

    #[test]
    fn f3_lifts_bare_integer() {
        lift!("there are 246 of them\n", Number => "246/1");
    }

    #[test]
    fn f3_does_not_lift_quantity() {
        // Units are a separate F3 unit; a Quantity does not rationalize here.
        no_lift!("the 246 GeV scale\n", Quantity);
    }

    #[test]
    fn f3_does_not_lift_approximate_number() {
        // An approximate value has no exact rational above it; the floor holds.
        region!("about ~22 things\n", Number @ F2 => "~22");
        no_lift!("about ~22 things\n", Number);
    }

    /// The golden vector: the cross-version contract, and the largest single
    /// `canon!` in the suite — one representative, pinned, proven idempotent.
    /// If this output moves, urtext's law changed and every downstream address
    /// moves with it.
    #[test]
    fn golden() {
        canon!(F1,
            "Title\n=====\n\nThe `K_STAR`  coupling is\nwrapped   across lines.  \nHard-broken here.\n\n    code  block\n\n* item one\n  continued\n2) item two\n"
            => "# Title\n\nThe `K_STAR` coupling is wrapped across lines. \\\nHard-broken here.\n\n    code  block\n\n- item one continued\n2. item two\n");
    }
}
