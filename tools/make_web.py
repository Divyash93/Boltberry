"""Makes the player for web pages. Build Boltberry again after it, and it can make .html games.

    python tools/make_web.py

It needs Rust for browsers and wasm-bindgen, and says how to get them if they are missing. If
wasm-opt is there too, the player gets a bit smaller and faster. It writes player.js and
player.wasm.gz into target/web/.
"""
import gzip, os, pathlib, shutil, subprocess, sys, tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "target" / "web"
TARGET = "wasm32-unknown-unknown"
# What every browser knows that can play our games.
KNOWN = ["simd", "bulk-memory", "nontrapping-float-to-int", "sign-ext", "mutable-globals", "reference-types", "multivalue"]


def run(*words, **more):
    if subprocess.run([str(w) for w in words], cwd=ROOT, **more).returncode:
        sys.exit(f"\nThe web player is not made: {pathlib.Path(words[0]).stem} found a problem, see above.")


def answer(*words):
    """What a program says, or nothing if it is not there."""
    try:
        return subprocess.run(words, cwd=ROOT, capture_output=True, text=True).stdout.strip()
    except FileNotFoundError:
        return ""


def missing(what, how):
    sys.exit(f"The web player can not be made: {what}. Run this once:\n\n    {how}\n")


def look_for_tools():
    if not answer("cargo", "--version"):
        sys.exit("The web player can not be made: Rust is missing. Get it from https://rustup.rs")
    if not pathlib.Path(answer("rustc", "--print", "target-libdir", "--target", TARGET) or "missing").is_dir():
        missing("Rust can not build for browsers yet", f"rustup target add {TARGET}")
    # Both halves must have the same number, or the page does not start.
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    wanted = next(p["version"] for p in lock["package"] if p["name"] == "wasm-bindgen")
    here = answer("wasm-bindgen", "--version").removeprefix("wasm-bindgen ")
    if here != wanted:
        what = f"wasm-bindgen is {here}, but it must be {wanted}" if here else "wasm-bindgen is missing"
        missing(what, f"cargo install wasm-bindgen-cli --locked --version {wanted}")


def main():
    look_for_tools()
    # Our flags replace the ones in .cargo/config.toml, so those are taken along.
    config = tomllib.loads((ROOT / ".cargo" / "config.toml").read_text(encoding="utf-8"))
    home = pathlib.Path(os.environ.get("CARGO_HOME") or pathlib.Path.home() / ".cargo")
    # Without the others, the folders of the person who builds it, with their name, are inside.
    flags = config["target"][TARGET]["rustflags"] + [f"--remap-path-prefix={home}=cargo", f"--remap-path-prefix={ROOT}=boltberry"]
    env = os.environ | {"CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)}
    run("cargo", "build", "--release", "--locked", "-p", "bolt", "-j", "3", "--target", TARGET, "--target-dir", OUT, env=env)

    made = OUT / "made"
    built = OUT / TARGET / "release" / "bolt.wasm"
    run("wasm-bindgen", "--target", "no-modules", "--no-typescript", "--remove-name-section", "--remove-producers-section",
        "--out-dir", made, "--out-name", "player", built)
    program = made / "player_bg.wasm"
    if better := shutil.which("wasm-opt"):
        run(better, "-O3", *(f"--enable-{k}" for k in KNOWN), program, "-o", program)

    code, player = (made / "player.js").read_bytes(), program.read_bytes()
    private = str(pathlib.Path.home()).lower()
    if any(p.encode() in (code + player).lower() for p in (private, private.replace("\\", "/"))):
        sys.exit("The web player still has your own folder in it")
    # Without a time inside, the same program always gives the same file.
    small = gzip.compress(player, 9, mtime=0)
    (OUT / "player.js").write_bytes(code)
    (OUT / "player.wasm.gz").write_bytes(small)
    print(f"The web player is ready: {len(player) / 1e6:.1f} MB, and {len(small) / 1e6:.1f} MB when it is packed. Now build Boltberry again.")


main()
