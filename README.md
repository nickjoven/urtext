# urtext

The canonical content form for prose documents. **Content in → bytes out.**

`normalize` is a pure function from document text to canonical bytes: same
content, same bytes, regardless of editor, wrap width, line endings, or
whitespace habits. Deterministic, idempotent, and **metadata cannot enter** —
path, author, timestamp, and position have no way into the signature, so they
can never bind into the bytes. They travel beside the content, in whatever
layer wants them.

## Position in the stack

Each layer owns one question and answers it for the layers above:

| layer | question | owner |
|---|---|---|
| storage | where are bytes kept? | ket-cas |
| **content** | **what are this document's content bytes?** | **urtext** |
| sealing / agreement | what is addressed, witnessed, agreed? | canon.d |
| interpretation | what does the content claim? | structurers (agents, humans) |

urtext deliberately does **not** hash, store, or extract. A document's
canonical bytes are what the substrate seals and what structurers read; two
documents with the same content produce the same bytes *before* any hash is
taken, so addressing never forks on formatting noise.

## Noise classes (v0.1)

| class | variance | canonical form |
|---|---|---|
| N1 | Unicode encoding forms | NFC |
| N2 | CRLF / CR line endings | LF |
| N3 | trailing whitespace | stripped (hard break → `\`) |
| N4 | blank-line runs, leading/trailing blanks | one separator; single final LF |
| N5 | hard-wrapped paragraphs | one line per paragraph |
| N6 | setext headings, trailing `#` | ATX, `# text` |
| N7 | `*`/`+` bullets, `1)` delimiters | `-`, `1.` |
| N8 | thematic-break variants | `---` |
| N9 | fence char/length variants | ` ``` ` |

Verbatim regions (never reflowed, N3 only): YAML frontmatter, fenced code,
indented code, `$$` math blocks, tables, blockquotes. Whitespace inside inline
code spans is content and is preserved.

Deliberately **out of scope**: emphasis-marker normalization (`_x_` vs `*x*`),
link-style normalization, anything semantic. Conservative beats clever — a
transform that might change meaning doesn't ship.

## CLI

```
urtext <files...>          normalize to stdout
urtext --check <files...>  exit 1 if any file is not canonical (CI lint)
urtext --write <files...>  rewrite in place
urtext                     stdin → stdout
```

Exit codes: 0 clean, 1 non-canonical (`--check`), 2 usage/IO.

## Validation

- 17 unit tests, including a golden vector (the cross-version contract: if the
  golden output moves, urtext's law changed and every downstream address moves
  with it).
- Corpus run over harmonics' 308 derivation documents: 0 errors,
  0 idempotence violations, 0 canonical-form collisions. 305/308 files carry
  removable noise (overwhelmingly N5 hard-wrapping).
