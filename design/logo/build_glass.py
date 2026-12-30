"""B · Rack Rows as a Liquid Glass study: Icon Composer layers + Default / Clear Light / Clear Dark preview.
Run: python3 design/logo/build_glass.py
"""
import pathlib

OUT = pathlib.Path(__file__).parent / "b-liquid-glass"
OUT.mkdir(exist_ok=True)
ROWS = (262, 437, 612)  # bar tops; bars 560x150 at x=232, shared 1024 canvas


def rrect(x, y, w, h, r):
    return (f"M{x+r} {y}H{x+w-r}A{r} {r} 0 0 1 {x+w} {y+r}V{y+h-r}A{r} {r} 0 0 1 {x+w-r} {y+h}"
            f"H{x+r}A{r} {r} 0 0 1 {x} {y+h-r}V{y+r}A{r} {r} 0 0 1 {x+r} {y}Z")


def circle(cx, cy, r):
    return f"M{cx-r} {cy}a{r} {r} 0 1 0 {2*r} 0a{r} {r} 0 1 0 {-2*r} 0Z"


def bar(y):
    # Bar with LED dot and slot knocked out (evenodd): identity survives when Clear strips colour.
    return rrect(232, y, 560, 150, 40) + circle(310, y + 75, 30) + rrect(392, y + 62, 320, 26, 13)


def svg(body):
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">{body}</svg>'


# Icon Composer layers: flat fills only; the system adds glass, specular and shadow.
layers = {
    "1-background.svg": '<rect width="1024" height="1024" fill="#2a6fd1"/>',
    "2-rows-dim.svg": f'<path fill="#fff" fill-opacity=".55" fill-rule="evenodd" d="{bar(ROWS[0])}{bar(ROWS[2])}"/>',
    "3-row-active.svg": f'<path fill="#fff" fill-rule="evenodd" d="{bar(ROWS[1])}"/>',
    "4-accent-led.svg": f'<path fill="#3fb27f" d="{circle(310, ROWS[1] + 75, 30)}"/>',
}
for name, body in layers.items():
    (OUT / name).write_text(svg(body))

MARK = (f'<svg viewBox="0 0 1024 1024" aria-hidden="true">'
        f'<path class="dim" fill-rule="evenodd" d="{bar(ROWS[0])}{bar(ROWS[2])}"/>'
        f'<path class="act" fill-rule="evenodd" d="{bar(ROWS[1])}"/>'
        f'<path class="led" d="{circle(310, ROWS[1] + 75, 30)}"/></svg>')


def icon(px, mode):
    return f'<div class="ic {mode}" style="--s:{px}px"><div class="tile"></div>{MARK}</div>'


modes = [("default", "Default"), ("clear-light", "Clear Light"), ("clear-dark", "Clear Dark")]
cols = "".join(
    f'<section id="{m}"><h2>{label}</h2>{icon(240, m)}'
    f'<div class="sz">{icon(64, m)}{icon(32, m)}{icon(16, m)}</div>'
    f'<div class="dock">{icon(56, m)}<span>BoQ Toolkit</span></div></section>'
    for m, label in modes)

NOISE = ("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='220' height='220'>"
         "<filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2'/></filter>"
         "<rect width='100%25' height='100%25' filter='url(%23n)' opacity='.16'/></svg>")

html = f'''<!doctype html><html lang="en"><meta charset="utf-8"><title>BoQ Toolkit — B Liquid Glass study</title>
<style>
body{{margin:0;font:14px/1.4 -apple-system,BlinkMacSystemFont,sans-serif;color:#fff}}
.wall{{min-height:100vh;padding:28px 32px;box-sizing:border-box;
 background:url("{NOISE}"),radial-gradient(circle at 12% 18%,#f2b66d 0,transparent 32%),
 radial-gradient(circle at 82% 22%,#7aa7ff 0,transparent 38%),radial-gradient(circle at 55% 85%,#e46f9a 0,transparent 40%),
 radial-gradient(circle at 25% 80%,#38b2a3 0,transparent 35%),linear-gradient(135deg,#3b2f6b,#1b2c4f 55%,#0f1a2e)}}
h1{{font-size:20px;margin:0 0 4px;text-shadow:0 1px 3px #0006}} .note{{margin:0 0 20px;opacity:.85;text-shadow:0 1px 3px #0006}}
.grid{{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:24px}}
section{{display:flex;flex-direction:column;align-items:center;gap:16px}}
h2{{font-size:16px;margin:0;text-shadow:0 1px 3px #0008}}
.sz{{display:flex;align-items:end;gap:18px}}
.dock{{display:flex;align-items:center;gap:10px;padding:8px 14px 8px 8px;font-weight:600;border-radius:22px;background:#0b10204d;backdrop-filter:blur(20px) saturate(1.4);
 box-shadow:inset 0 0 0 1px #ffffff40;text-shadow:0 1px 2px #0009}}
.ic{{position:relative;width:var(--s);height:var(--s);flex:none}}
.ic svg{{position:absolute;inset:0;width:100%;height:100%}}
.tile{{position:absolute;inset:9.77%;border-radius:22.45%/22.45%;overflow:hidden}}
/* preview-only material; real glass comes from macOS */
.default .tile{{background:linear-gradient(160deg,#4f93ecd9,#2a6fd1cc 45%,#1b4f9ce6);backdrop-filter:blur(calc(var(--s)*.05)) saturate(1.5);
 box-shadow:inset 0 calc(var(--s)*.012) calc(var(--s)*.01) #ffffffa0,inset 0 0 0 calc(var(--s)*.006) #ffffff55,0 calc(var(--s)*.03) calc(var(--s)*.06) #0007}}
.clear-light .tile{{background:#8a9ab840;backdrop-filter:blur(calc(var(--s)*.06)) saturate(1.3) brightness(.92);
 box-shadow:inset 0 calc(var(--s)*.012) calc(var(--s)*.01) #ffffffb0,0 calc(var(--s)*.03) calc(var(--s)*.06) #0005}}
.clear-dark .tile{{background:#10141c80;backdrop-filter:blur(calc(var(--s)*.06)) saturate(1.4) brightness(.8);
 box-shadow:inset 0 calc(var(--s)*.012) calc(var(--s)*.01) #ffffff70,inset 0 0 0 calc(var(--s)*.006) #ffffff40,0 calc(var(--s)*.03) calc(var(--s)*.06) #0008}}
.ic .dim{{fill:#fff;fill-opacity:.55}} .ic .act{{fill:#fff}}
.default .led{{fill:#3fb27f}} .clear-light .led,.clear-dark .led{{display:none}}
.ic svg{{filter:drop-shadow(0 calc(var(--s)*.008) calc(var(--s)*.01) #0004)}}
.tile::after{{content:"";position:absolute;inset:0;border-radius:inherit;padding:calc(var(--s)*.007);
 background:linear-gradient(140deg,#fffffff0,#ffffff30 35%,#ffffff08 60%,#ffffff70);
 -webkit-mask:linear-gradient(#000 0 0) content-box,linear-gradient(#000 0 0);-webkit-mask-composite:xor;mask-composite:exclude}}
.tile::before{{content:"";position:absolute;inset:0;background:radial-gradient(120% 60% at 30% 0%,#ffffff55,transparent 55%)}}
.clear-light .dim{{fill-opacity:.5}}
.clear-dark .dim{{fill-opacity:.55}}
</style><body><div class="wall">
<h1>BoQ Toolkit — B · Rack Rows, Liquid Glass</h1>
<p class="note">Static browser study on a textured wallpaper, not native Liquid Glass. Active (middle) row stays solid with a knocked-out LED, so the mark still reads in Clear modes without the green.</p>
<div class="grid">{cols}</div></div></body></html>'''
(OUT / "glass-study.html").write_text(html)
print("wrote", OUT)
