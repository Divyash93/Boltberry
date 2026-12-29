"""Makes the player for Android. Build Boltberry again after it, and it can make .apk games.

    python tools/make_android.py

Only this needs Java and the Android SDK, which come with Android Studio. Whoever makes games with
Boltberry does not need them. It writes player.apk and player.aab into target/android/, the second one for
Google Play. They have no game in them and no signature: both come from bolt/src/android.rs.
"""
import os, pathlib, re, shutil, subprocess, sys, zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
FROM = ROOT / "bolt" / "android"
OUT = ROOT / "target" / "android"


def run(*words):
    if subprocess.run([str(w) for w in words], cwd=ROOT).returncode:
        sys.exit(f"\nThe Android player is not made: {pathlib.Path(words[0]).stem} found a problem, see above.")


def newest(folder):
    """The one with the highest number, like build-tools/36.0.0."""
    number = lambda p: [int(n) for n in re.findall(r"\d+", p.name)]
    return max((p for p in folder.glob("*") if number(p)), key=number, default=None)


def main():
    usual = [os.environ.get("ANDROID_HOME"), os.environ.get("ANDROID_SDK_ROOT"), pathlib.Path(os.environ.get("LOCALAPPDATA", "")) / "Android" / "Sdk",
             pathlib.Path.home() / "Android" / "Sdk", pathlib.Path.home() / "Library" / "Android" / "sdk"]
    sdk = next((pathlib.Path(p) for p in usual if p and (pathlib.Path(p) / "build-tools").is_dir()), None)
    tools = sdk and newest(sdk / "build-tools")
    android = sdk and sdk / "platforms" / "android-36" / "android.jar"
    if not tools or not android.is_file():
        sys.exit("The Android player can not be made: in Android Studio, open SDK Manager and add Android 36 and the build tools.")
    javac = shutil.which("javac")
    if not javac:
        sys.exit("The Android player can not be made: Java (a JDK) is missing.")
    shutil.rmtree(OUT / "work", ignore_errors=True)
    work = OUT / "work"
    (work / "classes").mkdir(parents=True)

    run(javac, "-g:none", "-Xlint:-options", "--release", "8", "-cp", android, "-d", work / "classes", FROM / "Game.java")
    # The .jar and not d8.bat, which looks for another Java.
    run(shutil.which("java"), "-cp", tools / "lib" / "d8.jar", "com.android.tools.r8.D8", "--release", "--min-api", "24", "--lib", android,
        "--output", work, *(work / "classes").rglob("*.class"))

    # Every game gets its own pictures in their place.
    shutil.copytree(FROM / "res", work / "res")
    (work / "res" / "drawable-nodpi").mkdir()
    for name in ("icon", "back"):
        shutil.copy(ROOT / "tools" / "icon.png", work / "res" / "drawable-nodpi" / f"{name}.png")
    exe = ".exe" if os.name == "nt" else ""
    run(tools / f"aapt2{exe}", "compile", "--no-crunch", "--dir", work / "res", "-o", work / "res.zip")
    run(tools / f"aapt2{exe}", "link", "-I", android, "--manifest", FROM / "AndroidManifest.xml", "-o", work / "player.apk", work / "res.zip")
    with zipfile.ZipFile(work / "player.apk", "a") as apk:
        apk.write(work / "classes.dex", "classes.dex")
        names = apk.namelist()
    shutil.copy(work / "player.apk", OUT / "player.apk")

    # The same once more, in the form and the folders that Google Play wants.
    run(tools / f"aapt2{exe}", "link", "--proto-format", "-I", android, "--manifest", FROM / "AndroidManifest.xml", "-o", work / "play.apk", work / "res.zip")
    with zipfile.ZipFile(work / "play.apk") as play, zipfile.ZipFile(OUT / "player.aab", "w", zipfile.ZIP_DEFLATED) as aab:
        # A message with one field: the version of Google's tool for these files that this is made for.
        version = b"1.18.1"
        inside = bytes([0x12, len(version)]) + version
        aab.writestr("BundleConfig.pb", bytes([0x0A, len(inside)]) + inside)
        for name in play.namelist():
            aab.writestr("base/manifest/" + name if name == "AndroidManifest.xml" else "base/" + name, play.read(name))
        aab.write(work / "classes.dex", "base/dex/classes.dex")
    print(f"The Android player is ready: {(OUT / 'player.apk').stat().st_size / 1000:.0f} KB. Now build Boltberry again.\n  {'  '.join(names)}")


main()
