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

#[cfg(test)]
mod tests {
    use super::*;

    fn idempotent(input: &str) -> String {
        let once = normalize(input);
        assert_eq!(once, normalize(&once), "not idempotent for: {input:?}");
        once
    }

    #[test]
    fn n2_n3_line_endings_and_trailing_ws() {
        // One trailing space is noise; two is a CommonMark hard break (→ `\`).
        assert_eq!(idempotent("alpha \r\nbeta\r"), "alpha beta\n");
        assert_eq!(idempotent("alpha  \r\nbeta\r"), "alpha \\\nbeta\n");
    }

    #[test]
    fn n5_reflow_same_bytes_regardless_of_wrap() {
        let narrow = "The quick\nbrown fox jumps\nover the lazy\ndog.\n";
        let wide = "The quick brown fox jumps over the lazy dog.\n";
        assert_eq!(idempotent(narrow), idempotent(wide));
    }

    #[test]
    fn n5_hard_break_survives_reflow() {
        let got = idempotent("line one  \nline two\n");
        assert_eq!(got, "line one \\\nline two\n");
    }

    #[test]
    fn n6_setext_becomes_atx() {
        assert_eq!(idempotent("Title\n=====\n\nSub\n---\n"), "# Title\n\n## Sub\n");
        assert_eq!(idempotent("##  Spaced   ##\n"), "## Spaced\n");
    }

    #[test]
    fn n7_bullets_and_ordered_delimiters() {
        let got = idempotent("* one\n+ two\n  wrapped\n- three\n\n1) first\n2. second\n");
        assert_eq!(got, "- one\n- two wrapped\n- three\n\n1. first\n2. second\n");
    }

    #[test]
    fn n8_thematic_breaks() {
        assert_eq!(idempotent("a\n\n***\n\n_ _ _\n"), "a\n\n---\n\n---\n");
    }

    #[test]
    fn n9_fences_normalize_but_content_is_verbatim() {
        let got = idempotent("~~~~rust\nlet x  =  1;   \n~~~~\n");
        assert_eq!(got, "```rust\nlet x  =  1;\n```\n");
    }

    #[test]
    fn indented_code_is_never_reflowed() {
        let input = "para\n\n    K = 0.86196052    (fit)\n    K_lep = 0.86196057\n\nafter\n";
        let got = idempotent(input);
        assert!(got.contains("    K = 0.86196052    (fit)\n    K_lep = 0.86196057"));
    }

    #[test]
    fn inline_code_interior_whitespace_is_content() {
        let got = idempotent("see `a  b`   and    text\n");
        assert_eq!(got, "see `a  b` and text\n");
    }

    #[test]
    fn unmatched_backtick_is_literal() {
        assert_eq!(idempotent("a ` b   c\n"), "a ` b c\n");
    }

    #[test]
    fn math_blocks_verbatim() {
        let input = "$$\n\\sum_i  x_i\n$$\n";
        assert_eq!(idempotent(input), input);
    }

    #[test]
    fn frontmatter_verbatim() {
        let input = "---\nkey: value\n---\n\nBody text\nwrapped.\n";
        assert_eq!(idempotent(input), "---\nkey: value\n---\n\nBody text wrapped.\n");
    }

    #[test]
    fn tables_and_quotes_verbatim_modulo_n3() {
        let input = "| a | b |\n|---|---|\n| 1 | 2 |  \n\n> quoted\n> lines\n";
        let got = idempotent(input);
        assert!(got.contains("| 1 | 2 |\n"));
        assert!(got.contains("> quoted\n> lines\n"));
    }

    #[test]
    fn n4_blank_runs_and_edges() {
        assert_eq!(idempotent("\n\n\na\n\n\n\nb\n\n\n"), "a\n\nb\n");
        assert_eq!(idempotent(""), "");
    }

    #[test]
    fn n1_unicode_nfc() {
        // e + combining acute vs precomposed é
        assert_eq!(idempotent("caf\u{0065}\u{0301}\n"), "caf\u{00e9}\n");
    }

    #[test]
    fn metadata_cannot_enter() {
        // Not a test of behavior — of the signature. The only input is content.
        let f: fn(&str) -> String = normalize;
        let _ = f;
    }

    /// The golden vector: this exact output is the cross-version contract.
    /// If it moves, urtext's law changed and every downstream address moves.
    #[test]
    fn golden() {
        let input = "Title\n=====\n\nThe `K_STAR`  coupling is\nwrapped   across lines.  \nHard-broken here.\n\n    code  block\n\n* item one\n  continued\n2) item two\n";
        let expected = "# Title\n\nThe `K_STAR` coupling is wrapped across lines. \\\nHard-broken here.\n\n    code  block\n\n- item one continued\n2. item two\n";
        assert_eq!(idempotent(input), expected);
    }
}
