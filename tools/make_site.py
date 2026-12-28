"""Makes the website in docs/. The script page is made out of README.md, so both always say the same.

Run it after changing README.md or the pages below:  python tools/make_site.py
"""
import html, re, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"
README = (ROOT / "README.md").read_text(encoding="utf-8").replace("\r\n", "\n")
REPO = "https://github.com/Divyash93/Boltberry"
VERSION = re.search(r'^version = "(.*)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]

WORDS = set("""game berry piece level effect language start every frame seconds second touch if else repeat let make at remove
me other all last play music stop show and or not next restart go to use tile map edges tie untie rope rod spring hinge strength
glide in clip animate once states picture color size layer reach box capsule shape text align left right title background frames
pixels sharp bones video solid platform physics turns ignore bounce friction weight gravity chase camera world fixed always choice
label save pace volume parallax pivot endless clear light dark glow bloom vignette blur sharpen noise exposure brightness contrast temperature tint burst stream shake flash fade out life amount speed direction shader area key pressed here""".split())
TOKEN = re.compile(r'(?P<c>#[^\n]*)|(?P<s>"[^"\n]*")|(?P<d>(?<![\w.])-?\d+(?:\.\d+)?)|(?P<n>\b[A-Z]\w*)|(?P<w>[a-z_]\w*)|.', re.S)


def berry(code):
    def one(m):
        kind, word = m.lastgroup, html.escape(m[0], quote=False)
        if kind == "w":
            kind = "k" if m[0] in WORDS else None
        return f'<span class="{kind}">{word}</span>' if kind else word
    return f"<pre><code>{TOKEN.sub(one, code.strip(chr(10)))}</code></pre>"


def plain(code):
    return f"<pre><code>{html.escape(code.strip(chr(10)), quote=False)}</code></pre>"


def words(text):
    """`code`, **strong** and [links](x) of one line."""
    parts = re.split(r"`([^`]+)`", text)
    for i, p in enumerate(parts):
        p = html.escape(p, quote=False)
        if i % 2:
            parts[i] = f"<code>{p}</code>"
        else:
            p = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r'<a href="\2">\1</a>', p)
            parts[i] = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", p)
    return "".join(parts)


def table(rows, head=True, kind="cmd"):
    cells = [[c.strip() for c in r.strip().strip("|").split(" | ")] for r in rows]
    top = ""
    if head:
        top = "<thead><tr>" + "".join(f"<th>{words(c)}</th>" for c in cells[0]) + "</tr></thead>"
        cells = cells[1:]
    body = "".join("<tr>" + "".join(f"<td>{words(c)}</td>" for c in r) + "</tr>\n" for r in cells)
    return f'<div class="scroll"><table class="{kind}">{top}<tbody>\n{body}</tbody></table></div>'


def markdown(text):
    """The few forms that README.md uses. Code in it is Boltberry script, or a command."""
    out = []
    lines, i = text.strip("\n").split("\n"), 0
    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
        elif line.startswith("    "):
            j = i
            while j < len(lines) and (lines[j].startswith("    ") or not lines[j].strip()):
                j += 1
            code = "\n".join(l[4:] for l in lines[i:j]).rstrip("\n ")
            out.append(plain(code) if re.match(r"cargo |fn ", code) else berry(code))
            i = j
        elif line.startswith("|"):
            j = i
            while j < len(lines) and lines[j].startswith("|"):
                j += 1
            rows = [lines[i]] + lines[i + 2:j]
            out.append(table(rows))
            i = j
        else:
            j = i
            while j < len(lines) and lines[j].strip() and not lines[j].startswith(("|", "    ")):
                j += 1
            out.append(f"<p>{words(' '.join(l.strip() for l in lines[i:j]))}</p>")
            i = j
    return "\n".join(out)


def part(title):
    """What stands under a heading of README.md, without the headings below it."""
    m = re.search(rf"^#+ {re.escape(title)}\n(.*?)(?=^#+ |\Z)", README, re.S | re.M)
    assert m, f"README.md has no part called {title}"
    return m[1]


def name(title):
    return re.sub(r"\W+", "-", title.lower()).strip("-")


def page(file, title, about, body, side=None):
    links = [("index.html", "Home"), ("guide.html", "User guide"), ("script.html", "Script commands"), ("features.html", "Features"), ("future.html", "What comes next")]
    nav = "".join(f'<a href="{f}"{" aria-current=page" if f == file else ""}>{t}</a>' for f, t in links)
    if side:
        menu = "".join(f'<a href="#{name(t)}">{t}</a>' for t in side)
        body = f'<div class="docs"><aside class="side"><nav aria-label="On this page">{menu}</nav></aside><main>{body}</main></div>'
    else:
        body = f'<main class="wide">{body}</main>'
    (DOCS / file).write_text(f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{html.escape(about)}">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{html.escape(about)}">
<meta property="og:image" content="https://divyash93.github.io/Boltberry/pics/cave.webp">
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Ccircle cx='8' cy='9' r='6' fill='%23c4f042'/%3E%3Cpath d='M9 1 5 9h3l-1 6 4-8H8z' fill='%23161616'/%3E%3C/svg%3E">
<link rel="stylesheet" href="style.css">
</head>
<body>
<header class="top"><div><a class="brand" href="index.html"><b>Bolt</b>berry</a>{nav}<a class="out" href="{REPO}">GitHub</a></div></header>
{body}
<footer><div>Boltberry is made by Divyash and free under the <a href="{REPO}/blob/main/LICENSE">MIT licence</a>.</div></footer>
</body>
</html>
""", encoding="utf-8", newline="\n")


def picture(file, words_for_it, caption="", first=False):
    sizes = {"home": 517}
    tall = sizes.get(file, 841)
    img = f'<img src="pics/{file}.webp" width="1600" height="{tall}" alt="{html.escape(words_for_it)}"{"" if first else " loading=lazy"}>'
    return f'<figure><a href="pics/{file}.webp">{img}</a>{f"<figcaption>{caption}</figcaption>" if caption else ""}</figure>'


def h2(title):
    return f'<h2 id="{name(title)}">{title}</h2>'


if __name__ == "__main__":
    import site_pages
    site_pages.make()
