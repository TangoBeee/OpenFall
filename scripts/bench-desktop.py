"""Time MCP round trips on an idle desktop. Approve the fixture in Review once.
Settle measures post-act confirmation by a fresh observe. Act includes server verification.
On macOS supply a packaged binary with its review helper. Close the scratch document afterwards.
"""
import argparse
import ctypes
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / "benchmarks"), str(ROOT / "crates/desktop/tests/fixtures")]
from desktop import check_state, control, fixture, server
from metrics import report, runs


@contextmanager
def textedit(binary):
    services = ctypes.CDLL("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices")
    if not services.AXIsProcessTrusted():
        raise RuntimeError("Accessibility is off. No document opened.")
    if not binary.with_name("openfall-review").is_file():
        raise RuntimeError("Missing openfall-review beside the binary. No document opened.")
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / (Path(folder).name + ".txt")
        path.write_text("violet0")
        subprocess.run(["open", "-a", "TextEdit", path], check=True)
        yield path.stem, None


def benchmark(binary, count):
    mac = sys.platform == "darwin"
    observations, actions, settles = [], [], []
    with (textedit(binary) if mac else fixture()) as (title, state), server(binary) as client:
        client.attach("TextEdit" if mac else title, title)
        for i in range(count):
            start = time.perf_counter_ns()
            view = client.call("observe")
            observations.append((time.perf_counter_ns() - start) / 1e6)
            if title not in view["app"]:
                raise RuntimeError("fixture lost focus")
            field = control(view, rf'textarea .*"violet{i}".*\(editable.*' if mac else r".*\(editable.*")
            value = f"violet{i + 1}"
            start = time.perf_counter_ns()
            client.call("act", steps=[{"op": "fill", "id": field, "text": value}])
            end = time.perf_counter_ns()
            actions.append((end - start) / 1e6)
            if state:
                check_state(state, "0:" + value)
            after = client.call("observe")
            if title not in after["app"] or control(after, rf'.*"{value}".*\(editable.*') != field:
                raise RuntimeError("fixture did not settle")
            settles.append((time.perf_counter_ns() - end) / 1e6)
    report(observe_ms=observations, act_ms=actions, settle_ms=settles)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("-n", "--runs", type=runs, default=20)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/openfall")
    args = parser.parse_args()
    try:
        benchmark(args.binary.resolve(), args.runs)
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        sys.exit(str(error))
