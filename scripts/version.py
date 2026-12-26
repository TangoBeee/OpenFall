"""The version of the next build.

  git ls-remote --tags origin | python3 scripts/version.py next    prints it
  python3 scripts/version.py set 0.3.4                             writes it where it is needed

The first two numbers come from crates/desktop/Cargo.toml, the third counts up by itself. For a bigger
step, write the new version (such as 0.4.0) there; the next build takes it as it stands.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOML = ROOT / "crates/desktop/Cargo.toml"


def following(own, tags):
    """`own` is the version in Cargo.toml, `tags` any text with the tags so far."""
    a, b, c = map(int, own.split("."))
    used = [int(n) for x, y, n in re.findall(r"refs/tags/v(\d+)\.(\d+)\.(\d+)(?=\s|\^|$)", tags) if (int(x), int(y)) == (a, b)]
    return f"{a}.{b}.{max([c] + [n + 1 for n in used])}"


def put(path, pattern, version):
    text = path.read_bytes().decode()
    text, n = re.subn(pattern, lambda m: m[1] + version + m[2], text)
    if n != 1:
        sys.exit(f"{path.name}: the version should stand there once, not {n} times")
    path.write_bytes(text.encode())


def main(args):
    own = re.search(r'(?m)^version = "(\d+\.\d+\.\d+)"', TOML.read_text())[1]
    if args == ["next"]:
        print(following(own, sys.stdin.read()))
    elif len(args) == 2 and args[0] == "set" and re.fullmatch(r"\d+\.\d+\.\d+", args[1]):
        put(TOML, r'(?m)(^version = ")[^"]+(")', args[1])
        put(ROOT / "Cargo.lock", r'(name = "openfall"\r?\nversion = ")[^"]+(")', args[1])
        plist = ROOT / "native/macos/Info.plist"
        for key in ("CFBundleShortVersionString", "CFBundleVersion"):
            put(plist, rf"(<key>{key}</key>\s*<string>)[^<]+(</string>)", args[1])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
