"""Collects the licence texts of everything inside the program into LICENCES.txt.

Run it after changing Cargo.toml or Cargo.lock:  python tools/make_licences.py
"""
import collections, json, pathlib, re, subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
MIT = (ROOT / "LICENSE").read_text(encoding="utf-8").split("\n\n", 2)[2]


def libraries():
    """All libraries that end up in the program, or in the player for web pages, which is inside of it."""
    both = {p["id"]: p for system in ("x86_64-pc-windows-msvc", "wasm32-unknown-unknown") for p in libraries_for(system)}
    return sorted(both.values(), key=lambda p: (p["name"], p["version"]))


def libraries_for(system):
    """Not those that only help to build it."""
    ask = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", system]
    told = json.loads(subprocess.run(ask, cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout)
    package = {p["id"]: p for p in told["packages"]}
    needs = {n["id"]: n["deps"] for n in told["resolve"]["nodes"]}
    todo, found = [i for i, p in package.items() if p["name"] == "bolt"], set()
    while todo:
        now = todo.pop()
        if now not in found:
            found.add(now)
            todo += [d["pkg"] for d in needs[now] if any(k["kind"] is None for k in d["dep_kinds"])]
    return [package[i] for i in found if package[i]["source"]]


def clean(text):
    return "\n".join(l.rstrip() for l in text.replace("\r\n", "\n").replace("\f", "").strip("\n").split("\n"))


def files_of(folder):
    names = ("licen", "copying", "notice", "copyright", "unlicense")
    return sorted(f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(names))


def main():
    all_of_them = libraries()
    folder = {p["name"]: pathlib.Path(p["manifest_path"]).parent for p in all_of_them}
    apache_llvm = clean((folder["cranelift-codegen"] / "LICENSE").read_text(encoding="utf-8"))
    apache = apache_llvm.split("--- LLVM Exceptions")[0].strip()
    boost = clean(files_of(folder["error-code"])[0].read_text(encoding="utf-8"))
    texts, used = collections.OrderedDict(), []
    for p in all_of_them:
        who, licence = f'{p["name"]} {p["version"]}', p["license"].replace("/", " OR ").replace("  ", " ")
        files = files_of(pathlib.Path(p["manifest_path"]).parent)
        # Where one of several may be chosen, it is MIT: the shortest one.
        chosen = [f for f in files if "mit" in f.name.lower()] if " OR " in licence and "MIT" in licence else []
        files = (chosen + [f for f in files if re.match("notice|copyright", f.name.lower())]) if chosen else files
        if files:
            parts = [clean(f.read_text(encoding="utf-8", errors="replace")) for f in files]
        elif "MIT" in licence:
            people = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in p["authors"]) or f'the makers of {p["name"]}'
            parts = [clean(f"MIT License\n\nCopyright (c) {people}\n\n{MIT}")]
        elif "LLVM" in licence:
            parts = [apache_llvm]
        elif licence == "Apache-2.0":
            parts = [apache]
        elif licence == "BSL-1.0":
            parts = [boost]
        else:
            raise SystemExit(f"{who} has no licence text. Its licence is {licence}")
        for text in parts:
            texts.setdefault(text, []).append(who)
        used.append(f'  {who}: {licence}' + (f'\n    Its source code: https://crates.io/crates/{p["name"]}/{p["version"]}' if "MPL" in licence else ""))
    fonts = folder["dejavu"] / "assets" / "dejavu-fonts-ttf-2.37"
    texts.setdefault(clean((fonts / "LICENSE").read_text(encoding="utf-8", errors="replace")), []).append("the DejaVu fonts")
    texts.setdefault(clean(f"MIT License\n\nCopyright (c) The Rust Project Contributors\n\n{MIT}"), []).append("the Rust standard library")

    line = "=" * 80
    out = ["BOLTBERRY\n\nThe editor and every game made with it contain Boltberry and the free libraries below.\n"
           "A game's own scripts, pictures and sounds belong to those who made the game.\n",
           clean((ROOT / "LICENSE").read_text(encoding="utf-8")), f"\n{line}\nLIBRARIES\n", "\n".join(used)]
    for text, names in texts.items():
        out.append(f"\n{line}\nFor {', '.join(names)}:\n\n{text}")
    (ROOT / "LICENCES.txt").write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print(f"LICENCES.txt: {len(used)} libraries, {len(texts)} texts, {(ROOT / 'LICENCES.txt').stat().st_size // 1024} KB")


main()
