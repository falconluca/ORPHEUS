"""Render the README's local SVGs from documented release counts; stdlib only."""
from html import escape
import json
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "docs/assets"
DATA = json.loads((ASSETS / "verification-history.json").read_text(encoding="utf-8"))


def save(name, width, height, title, description, body):
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-labelledby="title desc">
<title id="title">{escape(title)}</title><desc id="desc">{escape(description)}</desc>
<style>text{{font-family:Segoe UI,Arial,sans-serif;fill:#e7edf5}}.mono{{font-family:Consolas,Menlo,monospace}}.muted{{fill:#9baec2}}.accent{{fill:#67e8c4}}</style>
{body}
</svg>
'''
    svg = svg.replace('font-size="10"', 'font-size="13"').replace('font-size="12"', 'font-size="15"')
    path = ASSETS / name
    temporary = path.with_suffix(".svg.tmp")
    with temporary.open("w", encoding="utf-8", newline="\n") as stream:
        stream.write(svg)
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, path)


def banner():
    rows = [("TARGET", "104319"), ("SERVER", DATA["server"]),
            ("CORE", "RUST + STATESCRIPT"), ("LIVE ACCEPTANCE", "IN PROGRESS")]
    body = '<rect width="1200" height="316" rx="16" fill="#0c1420"/>'
    body += '<path d="M0 252H1200M778 0V252" stroke="#263448"/>'
    body += '<text x="42" y="43" font-size="12" class="mono accent">PRESERVATION / PROTOCOL / COMBAT SYSTEMS</text>'
    body += '<text x="38" y="129" font-size="76" font-weight="700" letter-spacing="-3">ORPHEUS</text>'
    body += '<text x="42" y="169" font-size="23">Overwatch 1. Native Rust server.</text>'
    body += '<text x="42" y="206" font-size="15" class="muted">Shared systems. Authored behavior. Reproducible evidence.</text>'
    for i, (label, value) in enumerate(rows):
        y = 57 + i * 47
        body += f'<text x="810" y="{y}" font-size="10" class="mono muted">{label}</text>'
        body += f'<text x="810" y="{y + 20}" font-size="16" class="mono">{escape(value)}</text>'
    for x, value in [(42, f'{DATA["heroes"]} HEROES / ROSTER GATE'),
                     (449, f'{DATA["required_gates"]} FOCUSED GATES'),
                     (827, f'{DATA["workspace_passed"]:,} RUST TEST PASSES')]:
        body += f'<rect x="{x}" y="276" width="6" height="6" fill="#67e8c4"/>'
        body += f'<text x="{x + 16}" y="284" font-size="12" class="mono">{value}</text>'
    save("orpheus-server-overview.svg", 1200, 316, "ORPHEUS native server development overview",
         "Build 104319; server 962b8b2a6f. 32-hero roster gate, 45 focused gates and 1,352 Rust passes. Original-client acceptance remains in progress.", body)


def history():
    body = '<rect width="1200" height="650" rx="16" fill="#0c1420"/>'
    body += '<text x="40" y="46" font-size="23" font-weight="600">Verification history</text>'
    body += '<text x="40" y="73" font-size="13" class="muted">Recorded Rust passes per release. Test suites evolved between snapshots.</text>'
    origin, extent, maximum = 308, 780, 1400
    for tick in (0, 350, 700, 1050, 1400):
        x = origin + extent * tick / maximum
        body += f'<path d="M{x} 110V565" stroke="#243349"/>'
        body += f'<text x="{x}" y="591" text-anchor="middle" font-size="12" class="mono muted">{tick:,}</text>'
    for i, row in enumerate(DATA["releases"]):
        y = 123 + 48 * i
        current = i == len(DATA["releases"]) - 1
        color = "#67e8c4" if current else "#507188"
        length = extent * row["passed"] / maximum
        body += f'<text x="40" y="{y + 4}" font-size="14" class="mono">{row["server"]}</text>'
        body += f'<text x="184" y="{y + 4}" font-size="12" class="mono muted">{row["date"][5:]}</text>'
        body += f'<rect x="{origin}" y="{y - 16}" width="{length:.2f}" height="27" rx="3" fill="{color}"/>'
        body += f'<text x="{origin + length + 12:.2f}" y="{y + 3}" font-size="13" class="mono">{row["passed"]:,}</text>'
    body += '<text x="40" y="628" font-size="12" class="muted">These are test counts, not a percentage of playable abilities or client visual acceptance.</text>'
    save("verification-history.svg", 1200, 650, "Recorded Rust test passes by server release",
         DATA["scope"] + " Latest release: 1,352 passes, zero failures and 344 default ignored tests.", body)


if __name__ == "__main__":
    banner()
    history()
    print("Rendered two README SVGs from docs/assets/verification-history.json")
