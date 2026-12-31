#!/usr/bin/env python3
r"""Owner's Manual Booklet (DesignCraft A5 PDF + Reflowable EPUB 3) Generator.

Usage:
  uv run python scripts/build_booklet.py --repo .
  uv run python scripts/build_booklet.py --repo . --epub-only
"""

from __future__ import annotations

import argparse
import base64
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from epub_booklet_builder import build_epub

DC_CLI = Path(r"C:\Program Files\DesignCraft\designcraft-cli.exe")
W = 420.0  # A5 width in pt
H = 595.0  # A5 height in pt
M = 30.0  # Margin in pt
LIST_INDENT = 36.0  # Indent of imported list items
FLOW_BOTTOM = 46.0  # Space under the chapter text, for the footer


def clean_md(text: str) -> str:
    text = re.sub(r"\[!\[[^\]]*\]\([^)]+\)\]\([^)]+\)", "", text)  # linked badges
    text = re.sub(r"!\[[^\]]*\]\([^)]+\)", "", text)
    text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"\1", text)
    text = re.sub(r"\*([^*]+)\*", r"\1", text)
    text = re.sub(r"`([^`]+)`", r"\1", text)
    text = re.sub(r"\\([\\`*_{}\[\]()#+\-.!$|])", r"\1", text)  # markdown escapes such as \$
    return re.sub(r"\s+", " ", text).strip()


def detect_version(repo: Path) -> str:
    cargo = repo / "Cargo.toml"
    if cargo.exists():
        m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', cargo.read_text(encoding="utf-8", errors="ignore"))
        if m:
            return m.group(1)
    pyproj = repo / "pyproject.toml"
    if pyproj.exists():
        m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', pyproj.read_text(encoding="utf-8", errors="ignore"))
        if m:
            return m.group(1)
    pkg = repo / "package.json"
    if pkg.exists():
        try:
            data = json.loads(pkg.read_text(encoding="utf-8"))
            if isinstance(data.get("version"), str):
                return data["version"]
        except (OSError, json.JSONDecodeError) as exc:
            print(f"Skipping package.json version parse: {exc}")
    return "0.1.0"


def trim_clean(text: str, limit: int) -> str:
    if len(text) <= limit:
        return text
    cut = text[:limit]
    last_dot = cut.rfind(". ")
    if last_dot >= limit // 2:
        return cut[: last_dot + 1].strip()
    last_sp = cut.rfind(" ")
    return (cut[:last_sp] if last_sp > 20 else cut).rstrip(" ,;-+&(")


def fit_lines(text: str, limit: int) -> str:
    """Keep whole lines up to limit characters, so no bullet is cut mid-word."""
    kept: list[str] = []
    for line in text.split("\n"):
        if kept and len("\n".join([*kept, line])) > limit:
            break
        kept.append(line)
    return "\n".join(kept)


def detect_title_and_tagline(repo: Path) -> tuple[str, str]:
    readme = repo / "README.md"
    title = repo.name
    tagline = f"{repo.name} Studio Owner's Manual & Reference Guide"
    if not readme.exists():
        return title, tagline
    lines = readme.read_text(encoding="utf-8", errors="ignore").splitlines()
    for line in lines:
        s = line.strip()
        if s.startswith("# "):
            title = clean_md(s[2:])
            break
    in_code = False
    for i, line in enumerate(lines):
        s = line.strip()
        if s.startswith("```"):
            in_code = not in_code
            continue
        if (
            in_code
            or not s
            or s.startswith("#")
            or s.startswith("![")
            or s.startswith("[![")
            or s.startswith("<")
            or s.startswith(">")
            or s.startswith("|")
        ):
            continue
        cleaned = clean_md(s)
        if cleaned.endswith(":") or cleaned.lower().startswith(
            (
                "tell claude",
                "tell cursor",
                "installs the windows",
                "from a local checkout",
                "or from a local checkout",
                "powershell ",
                "cargo ",
            )
        ):
            continue
        if len(cleaned) >= 25:
            # Whole sentences, as many as fit; one may run over several lines of the README.
            rest = "\n".join(lines[i:]).split("\n\n", 1)[0]
            sentences = re.split(r"(?<=[.!?])\s+(?=[A-Z])", clean_md(rest))
            tagline = trim_clean(sentences[0], 210)
            for more in sentences[1:]:
                if len(tagline) + 1 + len(more) > 210:
                    break
                tagline += " " + more
            break
    return title, tagline


def _collect_guide_chapters(guide_dir: Path) -> list[Path]:
    """Collect docs/guide/ chapters in the reading order linked from index.md."""
    index_md = guide_dir / "index.md"
    if not index_md.exists():
        return []
    raw = index_md.read_text(encoding="utf-8", errors="ignore")
    ordered: list[Path] = [index_md]
    seen: set[Path] = {index_md.resolve()}
    for rel in re.findall(r"\[[^\]]+\]\(([^)#\s]+\.md)\)", raw):
        if rel.startswith(("http://", "https://")):
            continue
        target = (guide_dir / rel).resolve()
        if target.exists() and target not in seen:
            try:
                target.relative_to(guide_dir.resolve())
            except ValueError:
                continue
            ordered.append(target)
            seen.add(target)
    return ordered


def collect_chapters(repo: Path, only: list[Path] | None = None) -> list[dict]:
    docs_dir = repo / "docs"
    guide_dir = docs_dir / "guide"
    wb_dir = docs_dir / "workbenches"
    candidates: list[Path] = []
    if only:
        candidates = only
    elif (guide_dir / "index.md").exists():
        candidates = _collect_guide_chapters(guide_dir)
    else:
        if wb_dir.is_dir():
            candidates.extend(sorted(wb_dir.glob("*.md")))
        if docs_dir.is_dir():
            for p in sorted(docs_dir.glob("*.md")):
                if p.name.upper().startswith("ANALYSIS_") or p.name.upper().startswith("STORYTOLD_"):
                    continue
                candidates.append(p)
        if (repo / "HELP.md").exists():
            candidates.insert(0, repo / "HELP.md")

    chapters: list[dict] = []
    for md_path in candidates:
        raw = md_path.read_text(encoding="utf-8", errors="ignore")
        title = md_path.stem.replace("_", " ").title()
        bullets: list[str] = []
        paras: list[str] = []
        in_code = False
        for line in raw.splitlines():
            s = line.strip()
            if s.startswith("```"):
                in_code = not in_code
                continue
            if in_code or not s or s == "---" or s.startswith("|"):
                continue
            if s.startswith("# ") and title == md_path.stem.replace("_", " ").title():
                title = clean_md(s[2:])
            elif s.startswith("## "):
                bullets.append(clean_md(s[3:]))
            elif s.startswith("- ") and len(bullets) < 10:
                bullets.append(trim_clean(clean_md(s[2:]), 130))
            elif not s.startswith("#") and len(paras) < 3:
                c = clean_md(s)
                if len(c) >= 20:
                    paras.append(c)
        chapters.append(
            {
                "title": trim_clean(title, 72),
                "file": md_path.name,
                "summary": trim_clean(" ".join(paras), 460) or f"Documentation chapter from {md_path.name}.",
                "bullets": bullets[:10],
                "raw_md": raw,
            }
        )
    return chapters


def find_images(repo: Path, cover_override: Path | None) -> tuple[Path | None, list[Path]]:
    cover = cover_override if (cover_override and cover_override.exists()) else None
    assets_dir = repo / "docs" / "assets"
    shots: list[Path] = []
    for folder in (
        repo / "docs" / "guide" / "images",
        repo / "docs" / "screenshots",
        repo / "docs" / "images",
        repo / "assets",
    ):
        if folder.is_dir():
            shots.extend(sorted([p for p in folder.iterdir() if p.suffix.lower() in {".png", ".jpg", ".jpeg"}]))
    if cover is None and assets_dir.is_dir():
        imgs = sorted([p for p in assets_dir.iterdir() if p.suffix.lower() in {".png", ".jpg", ".jpeg"}])
        if imgs:
            cover = imgs[0]
    if cover is None and shots:
        # Prefer battle/main console shot for cover when available
        preferred = [s for s in shots if any(k in s.stem.lower() for k in ("battle", "studio", "main", "cover"))]
        cover = preferred[0] if preferred else shots[0]
    return cover, shots


def match_chapter_screenshot(ch_file: str, ch_title: str, shots: list[Path]) -> Path | None:
    """Match a chapter markdown file to an inline UI screenshot by stem, numeric prefix, or keywords."""
    if not shots:
        return None
    ch_stem = Path(ch_file).stem.lower()
    for s in shots:
        if s.stem.lower() == ch_stem:
            return s
    # Keyword & domain-alias overlap (e.g. audio/mixing -> console/4deck, skins/midi -> panel/settings)
    aliases = {
        "audio": ("console", "4deck", "battle", "mixer"),
        "mixing": ("console", "4deck", "battle"),
        "crates": ("crates", "crate", "split", "prep"),
        "skins": ("panel", "settings", "daylight"),
        "midi": ("settings", "panel", "console"),
        "lighting": ("battle", "daylight", "panel"),
        "fleet": ("battle", "console", "split"),
        "organ": ("organ", "pipe"),
    }
    raw_tokens = {t for t in re.split(r"[^a-z0-9]+", f"{ch_stem} {ch_title.lower()}") if len(t) >= 4}
    ch_tokens = set(raw_tokens)
    for tok in raw_tokens:
        ch_tokens.update(aliases.get(tok, ()))
    best_shot: Path | None = None
    best_score = 0
    for s in shots:
        s_tokens = {t for t in re.split(r"[^a-z0-9]+", s.stem.lower()) if len(t) >= 4}
        score = len(ch_tokens & s_tokens)
        if score > best_score:
            best_score = score
            best_shot = s
    if best_shot is not None:
        return best_shot
    # Numeric prefix match only if screenshot starts with the exact chapter prefix (e.g. 01_ vs 01_)
    m = re.match(r"^(\d{2})_", ch_stem)
    if m:
        prefix = m.group(1) + "_"
        for s in shots:
            if s.stem.lower().startswith(prefix):
                return s
    return None


def add_rect(steps: list, spread: int, rect: list[float], swatch: str) -> None:
    steps.append({"command": "frame.create", "params": {"spread": spread, "rect": rect, "content": "unassigned"}})
    steps.append({"command": "object.fill", "params": {"swatch": swatch}})


def add_text(steps: list, spread: int, rect: list[float], text: str, style_name: str) -> None:
    steps.append(
        {
            "command": "frame.create",
            "params": {"spread": spread, "rect": rect, "content": "text", "text": text, "caret": True},
        }
    )
    steps.append({"command": "edit.selectAll", "params": {}})
    steps.append({"command": "style.paragraph.apply", "params": {"name": style_name, "clearOverrides": True}})


def add_image(steps: list, spread: int, rect: list[float], img_path: Path) -> None:
    if not img_path.exists():
        return
    steps.append({"command": "place.load", "params": {"path": str(img_path), "embed": True}})
    steps.append({"command": "place.drop", "params": {"spread": spread, "x": rect[0], "y": rect[1], "rect": rect}})


def add_para_style(
    steps: list, name: str, size: float, leading: float, fill: str, bold: bool = False, **para: object
) -> None:
    chars = {
        "fontFamily": "Segoe UI",
        "fontStyle": "Bold" if bold else "Regular",
        "size": size,
        "leading": {"kind": "points", "value": leading},
        "fill": fill,
    }
    steps.append(
        {
            "command": "style.paragraph.create",
            # No hyphenation: a hyphen added inside a command or tool name would be read as part of it.
            "params": {"name": name, "chars": chars, "para": {"hyphenate": False, **para}},
        }
    )


def print_md(raw: str) -> str:
    """Chapter Markdown for print: no first H1 (the page band shows it), no images, addresses spelled out."""
    out: list[str] = []
    in_code = False
    h1_seen = False
    for line in raw.splitlines():
        s = line.strip()
        if s.startswith("```"):
            in_code = not in_code
        elif not in_code:
            if s.startswith("# ") and not h1_seen:
                h1_seen = True
                continue
            if s.startswith("<") and s.endswith(">") and not s.startswith("<http"):
                continue
            line = re.sub(r"\[!\[[^\]]*\]\([^)]+\)\]\([^)]+\)", "", line)
            line = re.sub(r"!\[[^\]]*\]\([^)]+\)", "", line)
            line = re.sub(
                r"\[([^\]]+)\]\((https?://[^)\s]+)\)",
                lambda m: m[1] if m[1] == m[2] else f"{m[1]} ({m[2]})",
                line,
            )
            if s.startswith("|"):
                line = s  # An indented table would restart the numbering of the list it is in.
        out.append(line)
    return "\n".join(out).strip() + "\n"


def table_widths(md: str) -> list[list[float]]:
    """Column widths of every table, by how much text the columns hold, filling the text width."""
    tables: list[list[float]] = []
    lines = [ln.strip() for ln in re.sub(r"(?ms)^\s*```.*?^\s*```", "", md).splitlines()]
    for i, line in enumerate(lines[1:], start=1):
        if not (line.startswith("|") and re.fullmatch(r"[\s:|-]+", line) and lines[i - 1].startswith("|")):
            continue
        rows = [lines[i - 1]]
        for row in lines[i + 1 :]:
            if not row.startswith("|"):
                break
            rows.append(row)
        cells = [[c.strip() for c in re.split(r"(?<!\\)\|", r.strip("|"))] for r in rows]
        count = len(cells[0])
        # The square root keeps a short column readable beside a very long one.
        weights = [max(len(r[c]) if c < len(r) else 0 for r in cells) ** 0.5 + 2 for c in range(count)]
        # A table after a list item is set at the item's indent.
        before = next((ln for ln in reversed(lines[: i - 1]) if ln), "")
        indent = LIST_INDENT if re.match(r"([-*+]|\d+[.)])\s", before) else 0
        total = W - 2 * M - 1 - indent
        # Room for the longest word first, so "Implemented" is not broken; the rest by weight.
        longest = [max((len(x) for r in cells if c < len(r) for x in r[c].split()), default=0) for c in range(count)]
        least = [min(5.2 * n + 9, 90.0) for n in longest]
        scale = min(1.0, 0.8 * total / sum(least))
        least = [x * scale for x in least]
        tables.append([x + (total - sum(least)) * w / sum(weights) for x, w in zip(least, weights, strict=True)])
    return tables


def place_chapter(steps: list, ch: dict, page: int) -> int:
    """Put the chapter into a first frame on page (1-based), tables set; return that frame's step."""
    top = 256.0 if ch["shot"] is not None else 74.0
    # The frame first: file.place keeps to its own `rect` only on page 1.
    rect = [M, top, W - M, H - FLOW_BOTTOM]
    frame = len(steps)
    steps.append(
        {"command": "frame.create", "params": {"spread": page - 1, "rect": rect, "content": "text", "caret": True}}
    )
    md = print_md(ch["raw_md"])
    data = base64.b64encode(md.encode("utf-8")).decode("ascii")
    steps.append(
        {"command": "file.place", "params": {"base64": data, "name": "chapter.md", "styleConflicts": "useExisting"}}
    )
    # Code comes in as thin Courier New, blocks at 10 pt: a sturdier face, and blocks as large as the text.
    for old, new in (({"size": 10.0}, {"size": 8.4}), ({}, {"fontFamily": "Consolas"})):
        steps.append(
            {
                "command": "find.change",
                "params": {
                    "find": "",
                    "findFormat": {"chars": {"fontFamily": "Courier New", **old}},
                    "attrs": new,
                    "scope": "document",
                },
            }
        )
    for number, widths in enumerate(table_widths(md), start=1):
        table = {"story": f"${frame}.story", "table": number}  # "$N.story" is the result of step N
        for col, width in enumerate(widths):
            steps.append({"command": "table.setColumnWidth", "params": {**table, "col": col, "width": width}})
        steps.append({"command": "table.convertRowsToHeader", "params": {**table, "row": 0}})
        steps.append({"command": "table.setCell", "params": {**table, "row": 0, "fill": "TintCyan"}})
    return frame


def flow_chapter(steps: list, frame: int, page: int) -> None:
    """Thread the rest of the chapter from a new page (1-based) on, adding pages until it fits."""
    steps.append({"command": "layout.pages.insert", "params": {"count": 1}})
    rect = [M, 48, W - M, H - FLOW_BOTTOM]
    steps.append(
        {
            "command": "text.thread",
            "params": {"from": f"${frame}.id", "rect": rect, "spread": page - 1, "autoflow": True},
        }
    )


def add_page_frame(steps: list, sp: int, label: str, footer: str) -> None:
    """Footer, and on a continued chapter page the running header."""
    if label:
        add_text(steps, sp, [M, 22, W - M, 36], label, "FooterText")
        add_rect(steps, sp, [M, 38, W - M, 39], "WarmAmber")
    add_text(steps, sp, [M, 562, W - M, 580], f"{footer}  |  Page {sp + 1}", "FooterText")


def add_band(steps: list, sp: int, text: str, style: str) -> None:
    add_rect(steps, sp, [0, 0, W, 54], "Obsidian")
    add_rect(steps, sp, [0, 54, W, 58], "WarmAmber")
    add_text(steps, sp, [M, 17, W - M, 48], text, style)


def run_dc(steps: list[dict], *extra: str) -> list:
    """Run a DesignCraft script and return the result of every step."""
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8") as tf:
        json.dump(steps, tf)
        script_path = Path(tf.name)
    try:
        res = subprocess.run(  # noqa: S603
            [str(DC_CLI), "script", str(script_path), *extra],
            capture_output=True,
            text=True,
            encoding="utf-8",
        )
    finally:
        script_path.unlink(missing_ok=True)
    if res.returncode != 0:
        print("STDOUT:", res.stdout[-3000:])
        print("STDERR:", res.stderr)
        raise SystemExit(res.returncode)
    return json.loads(res.stdout)["results"]


def measure_chapters(chapters: list[dict]) -> list[int]:
    """Pages each chapter takes, from laying each one out in a throwaway document."""
    steps: list[dict] = []
    at: list[int] = []
    for ch in chapters:
        steps.extend(base_steps("measure", 1))
        frame = place_chapter(steps, ch, 1)
        steps.append({"command": "story.get", "params": {"story": f"${frame}.story"}})
        flow_chapter(steps, frame, 2)
        at.append(len(steps) - 1)
    results = run_dc(steps)
    # at: the threading; two steps before it: the story while it had only its first page
    return [2 + results[i]["pagesAdded"] if results[i - 2]["overset"] is not None else 1 for i in at]


def check_layout(inspected: dict, expected_pages: int) -> None:
    """Refuse a manual with cut-off text or with pages that are not where the contents say."""
    problems = [f"text does not fit in story {s.get('id')}" for s in inspected["stories"] if s.get("overset")]
    if inspected["pageCount"] != expected_pages:
        problems.append(f"{inspected['pageCount']} pages, expected {expected_pages}")
    if problems:
        raise SystemExit("Manual not written: " + "; ".join(problems))


def base_steps(doc_title: str, pages: int, soft: bool = False) -> list[dict]:
    steps: list[dict] = [
        {
            "command": "file.new",
            "params": {
                "intent": "print",
                "units": "points",
                "width": W,
                "height": H,
                "pages": pages,
                "facingPages": False,
                "margins": M,
                "title": doc_title,
            },
        },
        # WCAG AAA Hardware Manual Palette (strictly high-contrast light text on dark backgrounds)
        {"command": "swatch.create", "params": {"name": "Obsidian", "color": "#2F4A5F" if soft else "#101622"}},
        {"command": "swatch.create", "params": {"name": "WarmAmber", "color": "#D98E7A" if soft else "#F59E0B"}},
        {"command": "swatch.create", "params": {"name": "CoverCream", "color": "#F1F5F9"}},
        {"command": "swatch.create", "params": {"name": "SoftCream", "color": "#F5F2EA"}},
        {"command": "swatch.create", "params": {"name": "TintCyan", "color": "#EBF5FB"}},
        {"command": "swatch.create", "params": {"name": "InkDark", "color": "#141A26"}},
        {"command": "swatch.create", "params": {"name": "MutedSlate", "color": "#4B5563"}},
        # Paragraph Styles
        {
            "command": "style.paragraph.create",
            "params": {
                "name": "CoverTitle",
                "chars": {
                    "fontFamily": "Segoe UI",
                    "fontStyle": "Bold",
                    "size": 24,
                    "leading": {"kind": "points", "value": 28},
                    "fill": "[Paper]",
                },
            },
        },
        {
            "command": "style.paragraph.create",
            "params": {
                "name": "CoverSub",
                "para": {"hyphenate": False},
                "chars": {
                    "fontFamily": "Segoe UI",
                    "size": 10.5,
                    "leading": {"kind": "points", "value": 15},
                    "fill": "CoverCream",
                },
            },
        },
        {
            "command": "style.paragraph.create",
            "params": {
                "name": "PageHeader",
                "chars": {
                    "fontFamily": "Segoe UI",
                    "fontStyle": "Bold",
                    "size": 13.0,
                    "leading": {"kind": "points", "value": 16.5},
                    "fill": "[Paper]",
                },
            },
        },
        {
            "command": "style.paragraph.create",
            "params": {
                "name": "BodyText",
                "chars": {
                    "fontFamily": "Segoe UI",
                    "size": 8.8,
                    "leading": {"kind": "points", "value": 12.6},
                    "fill": "InkDark",
                },
            },
        },
        {
            "command": "style.paragraph.create",
            "params": {
                "name": "CalloutText",
                "para": {"hyphenate": False},
                "chars": {
                    "fontFamily": "Segoe UI",
                    "size": 8.2,
                    "leading": {"kind": "points", "value": 11.6},
                    "fill": "InkDark",
                },
            },
        },
        {
            "command": "style.paragraph.create",
            "params": {
                "name": "FooterText",
                "chars": {
                    "fontFamily": "Segoe UI",
                    "size": 7.5,
                    "leading": {"kind": "points", "value": 10},
                    "fill": "MutedSlate",
                },
            },
        },
    ]
    # The names DesignCraft gives imported Markdown, so the chapters take this look.
    base = {"fontFamily": "Segoe UI", "size": 8.8, "leading": {"kind": "points", "value": 12.6}, "fill": "InkDark"}
    steps.append(
        {
            "command": "style.paragraph.edit",
            "params": {"name": "[Basic Paragraph]", "chars": base, "para": {"hyphenate": False}},
        }
    )
    add_para_style(steps, "ArtTitle", 40, 46, "Obsidian", align="center")
    add_para_style(steps, "ArtSub", 13, 19, "Obsidian", align="center")
    add_para_style(steps, "ArtFoot", 8.5, 12, "[Paper]", align="center")
    add_para_style(steps, "ChapterTitle", 13.0, 15.5, "[Paper]", bold=True)
    add_para_style(steps, "Normal", 8.8, 12.6, "InkDark", spaceAfter=5)
    add_para_style(steps, "Heading 1", 13.0, 17, "InkDark", bold=True, spaceBefore=10, spaceAfter=4, keepWithNext=2)
    add_para_style(steps, "Heading 2", 11.5, 15, "InkDark", bold=True, spaceBefore=9, spaceAfter=4, keepWithNext=2)
    add_para_style(steps, "Heading 3", 9.6, 13, "InkDark", bold=True, spaceBefore=6, spaceAfter=3, keepWithNext=2)
    add_para_style(steps, "List Paragraph", 8.8, 12.6, "InkDark", spaceAfter=3)
    add_para_style(steps, "TOC Level 1", 9.4, 14, "InkDark", bold=True, spaceBefore=4)
    add_para_style(steps, "TOC Level 2", 8.6, 12.2, "InkDark", leftIndent=12)
    for level in ("TOC Level 1", "TOC Level 2"):
        steps.append(
            {
                "command": "type.tabs.add",
                "params": {"style": level, "position": W - 2 * M, "align": "right", "leader": "."},
            }
        )
    steps.append(
        {
            "command": "layout.marginsAndColumns",
            "params": {"parent": "A", "margins": {"top": 48, "bottom": FLOW_BOTTOM, "inside": M, "outside": M}},
        }
    )
    return steps


def shot_caption(shot: Path) -> str:
    return re.sub(r"^\d+\s+", "", shot.stem.replace("_", " ").replace("-", " ")).title()


def build_steps(
    repo: Path,
    title: str,
    tagline: str,
    version: str,
    chapters: list[dict],
    page_counts: list[int],
    cover_img: Path | None,
    shots: list[Path],
    cover_art: Path | None = None,
) -> tuple[list[dict], int]:
    """The whole manual as DesignCraft steps, and the number of pages it must have."""
    gallery = shots if len(shots) >= 2 else []
    steps = base_steps(f"{title} v{version} Manual", 2 + (len(gallery) + 1) // 2, soft=cover_art is not None)

    # Page 1: Cover, either full-page art with the title set over it or the standard layout
    if cover_art is not None:
        add_image(steps, 0, [0, 0, W, H], cover_art)
        add_text(steps, 0, [M, 52, W - M, 104], title, "ArtTitle")
        add_text(steps, 0, [M, 108, W - M, 152], f"Owner's Manual\nVersion {version}", "ArtSub")
        add_text(steps, 0, [M, 562, W - M, 580], f"github.com/sandraschi/{repo.name}", "ArtFoot")
    else:
        add_rect(steps, 0, [0, 0, W, 200], "Obsidian")
        add_rect(steps, 0, [0, 200, W, 206], "WarmAmber")
        add_text(steps, 0, [M, 34, W - M, 106], f"{title.upper()} v{version}\nOWNER'S MANUAL", "CoverTitle")
        add_text(steps, 0, [M, 114, W - M, 188], tagline, "CoverSub")
        if cover_img is not None:
            add_image(steps, 0, [M, 224, W - M, 488], cover_img)
        else:
            add_rect(steps, 0, [M, 240, W - M, 460], "SoftCream")
            add_text(
                steps,
                0,
                [M + 16, 265, W - M - 16, 440],
                (
                    f"{title} v{version}\n\n"
                    f"{len(chapters)} Documentation Chapters\n"
                    f"Auto-generated from {repo.name}/docs\n"
                    "Laid out natively with Storytold DesignCraft."
                ),
                "BodyText",
            )
        add_text(
            steps,
            0,
            [M, 512, W - M, 565],
            f"github.com/sandraschi/{repo.name}  |  v{version}\nTypeset natively with Storytold DesignCraft",
            "FooterText",
        )

    # Page 2: contents, filled in at the end, when the chapters are on their pages
    footer = f"{title} v{version} Manual"
    add_band(steps, 1, "CONTENTS & OVERVIEW", "PageHeader")
    add_rect(steps, 1, [M, 470, W - M, 548], "SoftCream")
    add_text(steps, 1, [M + 10, 478, W - M - 10, 544], f"ABOUT {title.upper()}\n{tagline}", "CalloutText")
    add_page_frame(steps, 1, "", footer)

    # Screenshots, two per page
    next_sp = 2
    for i in range(0, len(gallery), 2):
        add_band(steps, next_sp, "VISUAL TOUR", "ChapterTitle" if i == 0 else "PageHeader")
        for shot, top in zip(gallery[i : i + 2], (72, 316), strict=False):
            add_image(steps, next_sp, [M, top, W - M, top + 212], shot)
            add_text(steps, next_sp, [M, top + 216, W - M, top + 230], shot_caption(shot), "FooterText")
        add_page_frame(steps, next_sp, "", footer)
        next_sp += 1

    # Chapters in full
    for ch, pages in zip(chapters, page_counts, strict=True):
        steps.append({"command": "layout.pages.insert", "params": {"count": 1}})
        frame = place_chapter(steps, ch, next_sp + 1)
        if pages > 1:
            flow_chapter(steps, frame, next_sp + 2)
        add_band(steps, next_sp, ch["title"].upper(), "ChapterTitle")
        if ch["shot"] is not None:
            add_image(steps, next_sp, [M, 66, W - M, 232], ch["shot"])
            add_text(steps, next_sp, [M, 235, W - M, 249], f"UI View: {shot_caption(ch['shot'])}", "FooterText")
        for n in range(pages):
            add_page_frame(steps, next_sp + n, ch["title"] if n else "", footer)
        next_sp += pages

    # Contents: chapters, and their sections as long as they fit on the page
    sections = sum(len(re.findall(r"(?m)^## ", ch["raw_md"])) for ch in chapters)
    entries = [{"style": "ChapterTitle", "level": 1}]
    if sections + 2 * len(chapters) <= 26:
        entries.append({"style": "Heading 2", "level": 2})
    if len(chapters) > 16:
        small = {"size": 7.8, "leading": {"kind": "points", "value": 10.8}}
        steps.append(
            {
                "command": "style.paragraph.edit",
                "params": {"name": "TOC Level 1", "chars": small, "para": {"spaceBefore": 0}},
            }
        )
    steps.append(
        {
            "command": "toc.generate",
            "params": {
                "entries": entries,
                "title": "",
                "createBookmarks": True,
                "page": 2,
                "rect": [M, 70, W - M, 462],
            },
        }
    )

    # Back Cover
    steps.append({"command": "layout.pages.insert", "params": {"count": 1}})
    add_rect(steps, next_sp, [0, 0, W, H], "Obsidian")
    add_rect(steps, next_sp, [0, 0, W, 8], "WarmAmber")
    add_rect(steps, next_sp, [0, H - 8, W, H], "WarmAmber")
    add_text(steps, next_sp, [M, 130, W - M, 200], f"{title.upper()} v{version}", "CoverTitle")
    add_text(
        steps,
        next_sp,
        [M, 215, W - M, 430],
        f"{tagline}\n\n"
        f"Source & Releases:\n  https://github.com/sandraschi/{repo.name}\n\n"
        "Typeset natively with Storytold DesignCraft\n"
        "Parallel EPUB 3 edition available on GitHub Releases",
        "CoverSub",
    )

    return steps, next_sp + 1


def main() -> None:
    parser = argparse.ArgumentParser(description="Build a Storytold DesignCraft A5 Owner's Manual Booklet")
    parser.add_argument("--repo", required=True, help="Path to target Craft or MCP repository")
    parser.add_argument("--title", default=None, help="Override booklet title")
    parser.add_argument("--version", default=None, help="Override version string")
    parser.add_argument("--cover", default=None, help="Optional cover image path")
    parser.add_argument(
        "--cover-art",
        default=None,
        help="Full-page A5 cover drawing, SVG (default: <repo>/docs/booklet/cover.svg when it exists)",
    )
    parser.add_argument("--out-dir", default=None, help="Output directory (default: <repo>/docs/booklet)")
    parser.add_argument(
        "--chapters",
        nargs="+",
        default=None,
        help=(
            "Markdown files in reading order, relative to the repo "
            "(default: docs/guide/index.md order when present, else HELP.md + docs/*.md)"
        ),
    )
    parser.add_argument("--no-epub", action="store_true", help="Skip parallel EPUB 3 generation")
    parser.add_argument("--epub-only", action="store_true", help="Build only the parallel EPUB 3 manual")
    parser.add_argument(
        "--sync-vendor",
        action="store_true",
        help="Vendor this script and epub_booklet_builder.py into <repo>/scripts/",
    )
    args = parser.parse_args()

    repo = Path(args.repo).resolve()
    if args.sync_vendor:
        src_dir = Path(__file__).resolve().parent
        dst_dir = repo / "scripts"
        dst_dir.mkdir(parents=True, exist_ok=True)
        banner = "# Vendored booklet/EPUB generator (auto-synced; edit canonical source, not this copy).\n"
        for src_name, dst_name in (
            ("build_craft_booklet.py", "build_booklet.py"),
            ("epub_booklet_builder.py", "epub_booklet_builder.py"),
        ):
            src_file = src_dir / src_name
            if src_file.exists():
                text = src_file.read_text(encoding="utf-8")
                if not text.startswith(banner):
                    lines = text.splitlines(keepends=True)
                    if lines and lines[0].startswith("#!"):
                        text = lines[0] + banner + "".join(lines[1:])
                    else:
                        text = banner + text
                (dst_dir / dst_name).write_text(text, encoding="utf-8", newline="\n")
        print(f"Vendored booklet scripts into {dst_dir}")

    if not args.epub_only and not DC_CLI.exists():
        raise SystemExit(f"Storytold DesignCraft CLI not found at {DC_CLI}")

    version = args.version or detect_version(repo)
    det_title, tagline = detect_title_and_tagline(repo)
    title = args.title or det_title
    only = [repo / c for c in args.chapters] if args.chapters else None
    if missing := [str(p) for p in only or [] if not p.is_file()]:
        raise SystemExit(f"No such chapter: {', '.join(missing)}")
    chapters = collect_chapters(repo, only)
    cover_img, shots = find_images(repo, Path(args.cover) if args.cover else None)
    cover_art = Path(args.cover_art).resolve() if args.cover_art else repo / "docs" / "booklet" / "cover.svg"
    if args.cover_art and not cover_art.is_file():
        raise SystemExit(f"No such cover drawing: {cover_art}")
    if args.cover or not cover_art.is_file():
        cover_art = None
    for ch in chapters:
        ch["shot"] = match_chapter_screenshot(ch["file"], ch["title"], shots)

    out_dir = Path(args.out_dir).resolve() if args.out_dir else (repo / "docs" / "booklet")
    out_dir.mkdir(parents=True, exist_ok=True)
    slug = repo.name.lower()
    out_dc = out_dir / f"{slug}-manual-v{version}.designcraft"
    out_pdf = out_dir / f"{slug}-manual-v{version}.pdf"
    out_epub = out_dir / f"{slug}-manual-v{version}.epub"
    out_thumb = out_dir / "cover_preview.png"

    if not args.epub_only:
        page_counts = measure_chapters(chapters)
        steps, total = build_steps(repo, title, tagline, version, chapters, page_counts, cover_img, shots, cover_art)
        steps.append({"command": "document.inspect", "params": {}})
        # Checked first and only then written, so a bad layout never replaces a good manual.
        check_layout(run_dc(steps)[-1], total)
        # The saved document's own preview is only 320 px high, too small for an e-book cover.
        png = {"path": str(out_thumb), "pages": [1], "ppi": 206}
        steps.append({"command": "file.exportPng", "params": png})
        run_dc(steps, "--save", str(out_dc), "--export", str(out_pdf))
        print(f"{total} pages, chapters: {page_counts}")

    if not args.no_epub:
        epub_cover = out_thumb if out_thumb.exists() else cover_img
        build_epub(out_epub, repo.name, title, tagline, version, chapters, epub_cover, shots)

    parts_msg = [f"Built {repo.name} v{version} manual ({len(chapters)} chapters):"]
    if out_pdf.exists() and not args.epub_only:
        parts_msg.append(f"{out_pdf.name} ({out_pdf.stat().st_size:,} B)")
    if out_epub.exists() and not args.no_epub:
        parts_msg.append(f"{out_epub.name} ({out_epub.stat().st_size:,} B)")
    print(" ".join(parts_msg))


if __name__ == "__main__":
    main()
