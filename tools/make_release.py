"""Makes the download for people who do not want to build anything: a .zip with the editor and two games.

    python tools/make_release.py

The number of the version is in Cargo.toml. The file is put into target/release-files/.
"""
import hashlib, os, pathlib, re, shutil, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
VERSION = re.search(r'^version = "(.*)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
OUT = ROOT / "target" / "release-files"
FOLDER = OUT / "Boltberry"
HOW = f"""Boltberry {VERSION}

Start:    Double-click Boltberry.exe
Learn:    https://divyash93.github.io/Boltberry/guide.html

Unpack the whole .zip first. Your games are in the folder "games", next to Boltberry.exe.

Windows may say "Windows protected your PC", because this program is new and not signed.
Click "More info", then "Run anyway". Only do this if you got it from
https://github.com/Divyash93/Boltberry/releases

A new version: unpack it somewhere else, then copy your games into its folder "games".
"""


def run(*words):
    subprocess.run(words, cwd=ROOT, check=True)


run(sys.executable, "-B", "tools/make_licences.py")
# It goes into the program, so that it can make web pages and Android apps.
run(sys.executable, "-B", "tools/make_web.py")
run(sys.executable, "-B", "tools/make_android.py")
# Without this, the folders of the person who builds it, with their name, are inside the program.
BUILD = ROOT / "target" / "for-release"
HOME = pathlib.Path(os.environ.get("CARGO_HOME") or pathlib.Path.home() / ".cargo")
flags = [f"--remap-path-prefix={HOME}=cargo", f"--remap-path-prefix={ROOT}=boltberry", "-Clink-arg=/PDBALTPATH:%_PDB%"]
os.environ["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
run("cargo", "build", "--release", "--locked", "-p", "bolt", "-j", "3", "--target-dir", str(BUILD))
PROGRAM = BUILD / "release" / "bolt.exe"
private = str(pathlib.Path.home()).encode().lower()
if private in PROGRAM.read_bytes().lower():
    sys.exit("The program still has your own folder in it")
shutil.rmtree(FOLDER, ignore_errors=True)
FOLDER.mkdir(parents=True)
run(str(PROGRAM), "release", str(FOLDER / "Boltberry.exe"), "tools/icon.png")
# Only what git knows, so nothing private or half finished gets in.
for name in subprocess.run(["git", "ls-files", "games"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.split("\n"):
    if name:
        (FOLDER / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, FOLDER / name)
shutil.copyfile(ROOT / "LICENCES.txt", FOLDER / "LICENCES.txt")
(FOLDER / "READ ME.txt").write_text(HOW, encoding="utf-8", newline="\r\n")
made = shutil.make_archive(str(OUT / f"Boltberry-{VERSION}-windows"), "zip", OUT, "Boltberry")
print(made, pathlib.Path(made).stat().st_size // 1024, "KB")
print("sha256", hashlib.sha256(pathlib.Path(made).read_bytes()).hexdigest())
