"""Build 3 logo directions (flat + glass study) and one offline comparison HTML.
Run: python3 design/logo/build.py
"""
import base64, pathlib

OUT = pathlib.Path(__file__).parent
BG, LIGHT, ACC, OK, INK = "#191d24", "#dbeafe", "#3b8beb", "#3fb27f", "#0e1014"
TILE = '<rect x="100" y="100" width="824" height="824" rx="185" fill="{bg}" stroke="#3a4352" stroke-width="8"/>'

# Each mark: (name, label, idea, flat_body, glass_body). Shared 1024 canvas.
MARKS = {
    "a-ledger": ("A · Ledger Check", "BoQ sheet + Comply tick. Reads as 'verified bill of quantities'.",
        f'''<rect x="262" y="232" width="440" height="560" rx="40" fill="{LIGHT}"/>
<rect x="262" y="232" width="440" height="120" rx="40" fill="{ACC}"/><rect x="262" y="312" width="440" height="40" fill="{ACC}"/>
<path d="M322 440H642M322 530H642M322 620H520" stroke="{BG}" stroke-width="30" stroke-linecap="round"/>
<path d="M520 650L610 740L790 540" fill="none" stroke="{BG}" stroke-width="150" stroke-linecap="round" stroke-linejoin="round"/>
<path d="M520 650L610 740L790 540" fill="none" stroke="{OK}" stroke-width="86" stroke-linecap="round" stroke-linejoin="round"/>''',
        '''<rect x="262" y="232" width="440" height="560" rx="40" fill="#fff" fill-opacity=".22" stroke="#fff" stroke-opacity=".55" stroke-width="6"/>
<path d="M322 440H642M322 530H642M322 620H520" stroke="#fff" stroke-opacity=".7" stroke-width="30" stroke-linecap="round"/>
<path d="M520 650L610 740L790 540" fill="none" stroke="#3fb27f" stroke-width="86" stroke-linecap="round" stroke-linejoin="round"/>'''),
    "b-rack": ("B · Rack Rows", "Three 1U servers that are also table rows. Hardware + line items.",
        "".join(
            f'<rect x="232" y="{y}" width="560" height="150" rx="34" fill="{ACC if i == 1 else LIGHT}"/>'
            f'<circle cx="310" cy="{y + 75}" r="24" fill="{OK if i == 1 else BG}"/>'
            f'<path d="M392 {y + 75}H712" stroke="{BG}" stroke-width="26" stroke-linecap="round" stroke-opacity="{.9 if i == 1 else .35}"/>'
            for i, y in enumerate((262, 437, 612))),
        "".join(
            f'<rect x="232" y="{y}" width="560" height="150" rx="34" fill="#fff" fill-opacity="{.38 if i == 1 else .18}" stroke="#fff" stroke-opacity=".55" stroke-width="6"/>'
            f'<circle cx="310" cy="{y + 75}" r="24" fill="{"#3fb27f" if i == 1 else "#fff"}"/>'
            f'<path d="M392 {y + 75}H712" stroke="#fff" stroke-opacity=".6" stroke-width="26" stroke-linecap="round"/>'
            for i, y in enumerate((262, 437, 612)))),
    "c-map": ("C · Map Bridge", "Requirement column linked to BoQ column: the ToC side-by-side mapping.",
        f'''<rect x="222" y="252" width="230" height="520" rx="40" fill="{LIGHT}"/>
<rect x="572" y="252" width="230" height="520" rx="40" fill="{ACC}"/>
<path d="M282 372H392M282 512H392M282 652H392" stroke="{BG}" stroke-width="30" stroke-linecap="round" stroke-opacity=".45"/>
<path d="M632 372H742M632 512H742M632 652H742" stroke="{BG}" stroke-width="30" stroke-linecap="round" stroke-opacity=".8"/>
<path d="M392 372C492 372 532 512 632 512M392 652C492 652 532 512 632 512" fill="none" stroke="{OK}" stroke-width="64" stroke-linecap="round"/>
<circle cx="632" cy="512" r="58" fill="{OK}"/>''',
        '''<rect x="222" y="252" width="230" height="520" rx="40" fill="#fff" fill-opacity=".18" stroke="#fff" stroke-opacity=".55" stroke-width="6"/>
<rect x="572" y="252" width="230" height="520" rx="40" fill="#fff" fill-opacity=".36" stroke="#fff" stroke-opacity=".55" stroke-width="6"/>
<path d="M282 372H392M282 512H392M282 652H392M632 372H742M632 512H742M632 652H742" stroke="#fff" stroke-opacity=".6" stroke-width="30" stroke-linecap="round"/>
<path d="M392 372C492 372 532 512 632 512M392 652C492 652 532 512 632 512" fill="none" stroke="#3fb27f" stroke-width="64" stroke-linecap="round"/>
<circle cx="632" cy="512" r="58" fill="#3fb27f"/>'''),
}


def svg(body, bg):
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">{TILE.format(bg=bg)}{body}</svg>'


def uri(s):
    return "data:image/svg+xml;base64," + base64.b64encode(s.encode()).decode()


cards = []
for key, (label, idea, flat, glass) in MARKS.items():
    f, g = svg(flat, BG), svg(glass, "#2b4a78")
    (OUT / f"{key}-flat.svg").write_text(f)
    (OUT / f"{key}-glass.svg").write_text(g)
    sizes = "".join(f'<img src="{uri(f)}" width="{n}" height="{n}" alt="">' for n in (64, 32, 16))
    cards.append(f'''<section><h2>{label}</h2><p>{idea}</p>
<div class="big"><img class="flat" src="{uri(f)}" alt="{label} flat"><img class="glass" src="{uri(g)}" alt="{label} glass study"></div>
<div class="sz light">{sizes}</div><div class="sz dark">{sizes}</div>
<div class="dock"><img src="{uri(f)}" width="56" height="56" alt=""><span>BoQ Toolkit</span></div></section>''')

html = f'''<!doctype html><html lang="en"><meta charset="utf-8"><title>BoQ Toolkit — logo choices</title>
<style>
body{{margin:0;padding:32px;background:#0e1014;color:#e6e8ec;font:14px/1.45 -apple-system,BlinkMacSystemFont,sans-serif}}
h1{{font-size:20px;margin:0 0 4px}} .note{{color:#8b93a3;margin:0 0 20px}}
.grid{{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:20px}}
section{{background:#191d24;border:1px solid #2a2f3a;border-radius:12px;padding:18px}}
h2{{font-size:16px;margin:0 0 4px}} p{{color:#8b93a3;margin:0 0 14px;min-height:42px}}
.big{{border-radius:10px;padding:14px;display:grid;place-items:center}}
.big img{{width:100%;max-width:260px;height:auto}}
body.glass .big{{background:radial-gradient(circle at 20% 20%,#6d8fbf,#2a3b55 45%,#11161f)}}
body:not(.glass) .big .glass, body.glass .big .flat{{display:none}}
.sz{{display:flex;align-items:end;gap:14px;padding:10px 14px;border-radius:8px;margin-top:10px}}
.sz img{{flex:none}} .light{{background:#f3f4f6}} .dark{{background:#0b0d11}}
.dock{{display:flex;align-items:center;gap:10px;margin-top:10px;color:#e6e8ec;font-weight:600}}
button{{font:inherit;background:#262c37;color:#e6e8ec;border:1px solid #2a2f3a;border-radius:8px;padding:6px 12px;margin-bottom:18px}}
</style><body>
<h1>BoQ Toolkit — 3 logo directions</h1>
<p class="note">Same 1024 canvas, app palette (blue #3b8beb, comply green #3fb27f). Glass = static browser study, not native Liquid Glass.</p>
<button onclick="document.body.classList.toggle('glass');this.textContent=document.body.classList.contains('glass')?'Show flat':'Show glass study'">Show glass study</button>
<div class="grid">{"".join(cards)}</div></body></html>'''
(OUT / "logo-choices.html").write_text(html)
print("wrote", OUT / "logo-choices.html")
