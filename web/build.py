#!/usr/bin/env python3
"""Inline the release wasm into a single self-contained demo.html.

No bundler, no server: the .wasm is base64-embedded and instantiated from
bytes, so the file opens from file:// on desktop or mobile. Run it through
`make build`, which builds the wasm with its source paths remapped; a wasm
that still names the directory it was built in is refused.
"""
import base64
import os
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).parent
WASM = ROOT / "target/wasm32-unknown-unknown/release/urtext_web.wasm"
OUT = ROOT / "demo.html"

if not WASM.exists():
    sys.exit(f"missing {WASM}; build the wasm first")

wasm = WASM.read_bytes()

# The page is committed and published, and base64 hides its contents from
# every text scan. Refuse a wasm that still names the machine it was built on
# (build with `make build`, which passes --remap-path-prefix).
roots = [str(ROOT.resolve().parent), os.environ.get("CARGO_HOME") or str(pathlib.Path.home() / ".cargo")]
leak = next((r for r in roots if r.encode() in wasm), None)
if leak is None:
    m = re.search(rb"/(?:home|Users)/[A-Za-z0-9._-]+/|[A-Za-z]:\\Users\\", wasm)
    leak = m.group(0).decode() if m else None
if leak:
    sys.exit(
        f"{WASM.name} embeds an absolute build path ({leak}...); "
        "rebuild with `make build` so the paths are remapped"
    )

b64 = base64.b64encode(wasm).decode()

TEMPLATE = r"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1">
<title>urtext — exact rationals, in your browser</title>
<style>
  :root {
    --bg:#0f1218; --panel:#171c24; --line:#2a313d; --text:#dfe4ec; --dim:#8b95a6;
    --num:#5b9dd9; --rat:#9d7bd8; --bad:#d9695f; --good:#6cbf8a; --f2:#d9a94a;
  }
  * { box-sizing:border-box; }
  body { margin:0; background:var(--bg); color:var(--text);
    font:15px/1.5 -apple-system,system-ui,"Segoe UI",sans-serif;
    -webkit-text-size-adjust:100%; padding:max(12px,env(safe-area-inset-left)); }
  .wrap { max-width:680px; margin:0 auto; padding-bottom:3rem; }
  h1 { font-size:1.15rem; margin:.6rem 0 .15rem; }
  .sub { color:var(--dim); font-size:.85rem; margin:0 0 1rem; }
  mono, code, .mono { font-family:"SF Mono","JetBrains Mono",ui-monospace,Menlo,Consolas,monospace; }
  .tabs { display:flex; gap:.4rem; margin-bottom:1rem; }
  .tab { flex:1; padding:.6rem; text-align:center; border:1px solid var(--line);
    border-radius:8px; background:var(--panel); color:var(--dim); cursor:pointer;
    font-size:.9rem; user-select:none; }
  .tab.on { color:var(--text); border-color:var(--num); }
  .card { background:var(--panel); border:1px solid var(--line); border-radius:10px;
    padding:1rem; margin-bottom:1rem; }
  label { display:block; color:var(--dim); font-size:.78rem; letter-spacing:.04em;
    text-transform:uppercase; margin-bottom:.4rem; }
  input[type=text], textarea { width:100%; background:#0d1016; color:var(--text);
    border:1px solid var(--line); border-radius:8px; padding:.7rem;
    font-family:"SF Mono",ui-monospace,Menlo,monospace; font-size:1rem; }
  textarea { min-height:140px; resize:vertical; line-height:1.45; }
  .chips { display:flex; flex-wrap:wrap; gap:.4rem; margin:.6rem 0 0; }
  .chip { padding:.35rem .6rem; border:1px solid var(--line); border-radius:99px;
    background:#0d1016; color:var(--dim); font-size:.82rem; cursor:pointer; }
  .chip.mono { font-family:"SF Mono",ui-monospace,monospace; }
  .big { font-size:2rem; font-family:"SF Mono",ui-monospace,monospace; color:var(--rat);
    word-break:break-all; margin:.2rem 0; }
  .row { display:flex; justify-content:space-between; gap:1rem; padding:.45rem 0;
    border-top:1px solid var(--line); font-family:"SF Mono",ui-monospace,monospace;
    font-size:.9rem; word-break:break-all; }
  .row .k { color:var(--dim); flex:0 0 auto; }
  .row .v { text-align:right; }
  .v.bad { color:var(--bad); } .v.good { color:var(--good); }
  .err { color:var(--bad); font-family:"SF Mono",ui-monospace,monospace; }
  .note { color:var(--dim); font-size:.8rem; margin-top:.6rem; }
  pre.canon { background:#0d1016; border:1px solid var(--line); border-radius:8px;
    padding:.7rem; overflow:auto; white-space:pre-wrap; word-break:break-word;
    font-size:.85rem; margin:0; }
  .reg { display:flex; align-items:baseline; gap:.5rem; padding:.35rem 0;
    border-top:1px solid var(--line); font-size:.85rem; }
  .badge { flex:0 0 auto; font-size:.68rem; padding:.05rem .4rem; border-radius:4px;
    font-family:"SF Mono",ui-monospace,monospace; }
  .F0 { background:#23262e; color:var(--dim); }
  .F1 { background:#1d2733; color:var(--num); }
  .F2 { background:#2c2516; color:var(--f2); }
  .kind { flex:0 0 84px; color:var(--dim); font-family:"SF Mono",ui-monospace,monospace; }
  .rtext { font-family:"SF Mono",ui-monospace,monospace; word-break:break-all; }
  .rlift { color:var(--rat); }
  footer { color:var(--dim); font-size:.75rem; text-align:center; margin-top:1.5rem; }
</style>
</head>
<body>
<div class="wrap">
  <h1>urtext — exact rationals</h1>
  <p class="sub">The Rust <span class="mono">Rat</span> layer (i128, gcd-reduced, never rounds), compiled to WebAssembly and run locally. No network, no server, no JS reimplementation — this is the same code the crate's tests exercise.</p>

  <div class="tabs">
    <div class="tab on" data-tab="rat">Rational</div>
    <div class="tab" data-tab="doc">Document</div>
  </div>

  <div id="tab-rat">
    <div class="card">
      <label>expression — a single number, or <span class="mono">a&nbsp;OP&nbsp;b</span> (spaces around + - * /)</label>
      <input type="text" id="expr" value="0.1 + 0.2" autocomplete="off" autocapitalize="off" spellcheck="false">
      <div class="chips" id="chips"></div>
    </div>
    <div class="card" id="rat-out"></div>
    <p class="note">The contrast row computes the same expression the way a calculator would: each operand rounded to the nearest f64, then the operation in floating point. Where it diverges from the exact value, that is the rounding the <span class="mono">Rat</span> layer refuses.</p>
  </div>

  <div id="tab-doc" style="display:none">
    <div class="card">
      <label>document text — formatting noise is collapsed; numeric spans are typed and lifted</label>
      <textarea id="doc" spellcheck="false"></textarea>
    </div>
    <div class="card">
      <label>canonical bytes (normalize)</label>
      <pre class="canon" id="canon"></pre>
    </div>
    <div class="card">
      <label>typed regions (floor · kind · text · F3 lift)</label>
      <div id="regions"></div>
    </div>
  </div>

  <footer>urtext-web · wasm built from the urtext repository</footer>
</div>

<script>
const WASM_B64 = "__WASM_B64__";
let X = null; // exports

function bytesFromB64(b64) {
  const bin = atob(b64);
  const u = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) u[i] = bin.charCodeAt(i);
  return u;
}
function mem() { return new Uint8Array(X.memory.buffer); }
function putStr(s) {
  const b = new TextEncoder().encode(s);
  const p = X.ualloc(b.length);
  mem().set(b, p);
  return [p, b.length];
}
function call(fn, s) {
  const [p, len] = putStr(s);
  const r = BigInt(X[fn](p, len)); // entry frees its own input buffer
  const ptr = Number(r >> 32n), olen = Number(r & 0xffffffffn);
  const out = new TextDecoder().decode(mem().slice(ptr, ptr + olen));
  X.ufree(ptr, olen);
  return JSON.parse(out);
}

function renderRat(d) {
  const out = document.getElementById('rat-out');
  if (!d.ok) { out.innerHTML = '<div class="err">' + d.error + '</div>'; return; }
  let h = '<div class="big">' + d.exact + '</div>';
  const rows = [];
  rows.push(['exact decimal', d.decimal, d.float_matches ? '' : 'good']);
  rows.push(['naive f64', d.float, d.float_matches ? '' : 'bad']);
  rows.push(['num / den', d.num + ' / ' + d.den, '']);
  rows.push(['integer', d.integer ? 'yes' : 'no', '']);
  for (const [k, v, cls] of rows)
    h += '<div class="row"><span class="k">' + k + '</span><span class="v ' + cls + '">' + v + '</span></div>';
  if (!d.float_matches)
    h += '<div class="note">f64 disagrees with the exact value here — the floating-point path lost precision; the rational did not.</div>';
  out.innerHTML = h;
}

function renderDoc(d) {
  document.getElementById('canon').textContent = d.canonical;
  let h = '';
  for (const r of d.regions) {
    let lift = '';
    if (r.rat) lift = ' <span class="rlift">→ ' + r.rat + ' = ' + r.decimal + '</span>';
    const t = r.text.length > 80 ? r.text.slice(0, 80) + '…' : r.text;
    h += '<div class="reg"><span class="badge ' + r.floor + '">' + r.floor + '</span>'
       + '<span class="kind">' + r.kind + '</span>'
       + '<span class="rtext">' + escapeHtml(t) + lift + '</span></div>';
  }
  document.getElementById('regions').innerHTML = h;
}
function escapeHtml(s){ return s.replace(/[&<>]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;'}[c])); }

const CHIPS = ["0.1 + 0.2", "26/38", "13/19", "1/3 + 1/6", "2.06e-5", "22/7 - 3", "355/113", "1/0"];
const DOC0 = "K_STAR\\n======\\n\\nThe coupling is 13/19, forced\\nat depth 6, and sits 0.594 σ\\nfrom the measurement.   \\n\\n    K = 0.86196052    (fit)\\n";

function evalRat() {
  try { renderRat(call('eval_expr', document.getElementById('expr').value)); }
  catch (e) { document.getElementById('rat-out').innerHTML = '<div class="err">' + e + '</div>'; }
}
function evalDoc() {
  try { renderDoc(call('analyze', document.getElementById('doc').value)); }
  catch (e) { document.getElementById('regions').innerHTML = '<div class="err">' + e + '</div>'; }
}

function wire() {
  const chips = document.getElementById('chips');
  for (const c of CHIPS) {
    const el = document.createElement('span');
    el.className = 'chip mono'; el.textContent = c;
    el.onclick = () => { document.getElementById('expr').value = c; evalRat(); };
    chips.appendChild(el);
  }
  document.getElementById('expr').addEventListener('input', evalRat);
  document.getElementById('doc').value = DOC0.replace(/\\n/g, '\n');
  document.getElementById('doc').addEventListener('input', evalDoc);
  document.querySelectorAll('.tab').forEach(t => t.onclick = () => {
    document.querySelectorAll('.tab').forEach(x => x.classList.remove('on'));
    t.classList.add('on');
    const which = t.dataset.tab;
    document.getElementById('tab-rat').style.display = which === 'rat' ? '' : 'none';
    document.getElementById('tab-doc').style.display = which === 'doc' ? '' : 'none';
    if (which === 'doc') evalDoc();
  });
  evalRat();
}

WebAssembly.instantiate(bytesFromB64(WASM_B64), {}).then(r => {
  X = r.instance.exports;
  wire();
}).catch(e => { document.body.innerHTML = '<pre style="color:#d9695f">wasm load failed: ' + e + '</pre>'; });
</script>
</body>
</html>
"""

OUT.write_text(TEMPLATE.replace("__WASM_B64__", b64))
kb = OUT.stat().st_size / 1024
print(f"wrote {OUT} ({kb:.0f} KB, wasm {len(WASM.read_bytes())/1024:.0f} KB)")
