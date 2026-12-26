"""Checks the website: every file and every place on a page that it points to is there."""
import re
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit

SITE = Path(__file__).resolve().parent.parent / "site"
wrong = []


def look(page, link):
    parts = urlsplit(link)
    if parts.scheme or parts.netloc:
        return
    path = unquote(parts.path)
    base = SITE if path.startswith("/") else page.parent
    target = page if not path else (base / path.lstrip("/")).resolve()
    if target.is_dir():
        target /= "index.html"
    if not target.is_file():
        wrong.append(f"{page.name}: {link} is not there")
    elif parts.fragment and target.suffix == ".html" and f'id="{parts.fragment}"' not in target.read_text():
        wrong.append(f"{page.name}: no place called #{parts.fragment} in {target.name}")


for page in SITE.glob("*.html"):
    for link in re.findall(r'\b(?:href|src)="([^"]*)"', page.read_text()):
        look(page, link)
for sheet in SITE.glob("*.css"):
    for link in re.findall(r"url\(([^)]*)\)", sheet.read_text()):
        link = link.strip("\"' ")
        if not link.startswith(("data:", "#")):
            look(sheet, link)
for needed in ("index.html", "404.html", "privacy.html", "terms.html", "robots.txt", "sitemap.xml", "links.js"):
    if not (SITE / needed).is_file():
        wrong.append(f"{needed} is missing")
print("\n".join(wrong) or "The website is complete")
sys.exit(bool(wrong))
