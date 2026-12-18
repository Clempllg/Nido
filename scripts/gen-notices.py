#!/usr/bin/env python3
"""Generates THIRD_PARTY_NOTICES.md: every shipped dependency (name, version, SPDX license)
plus the full license and notice texts found in each package's source.

Uses only `cargo tree`, `cargo metadata` and `pnpm licenses` (no extra tool; run
`pnpm install` and `cargo fetch` first so the sources are on disk). The llama.cpp license text
is fetched from the pinned tag. Identical texts are listed once with the packages they cover.
Re-run before each release:

    python3 scripts/gen-notices.py
"""
import json
import re
import subprocess
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TAG = (ROOT / "llama.cpp.version").read_text().strip()


def run(*cmd):
    return subprocess.run(cmd, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def rust_deps():
    out = run("cargo", "tree", "-p", "nido-app", "--target", "aarch64-apple-darwin",
              "-e", "normal", "--prefix", "none", "--format", "{p}|{l}")
    rows = set()
    for line in out.splitlines():
        pkg, _, lic = line.partition("|")
        lic = lic.replace("(*)", "").strip()  # drop cargo's "already shown" marker
        pkg = pkg.replace("(proc-macro)", "").strip()
        parts = pkg.split()
        if len(parts) < 2 or "(" in pkg and "(/" in pkg:  # skip workspace members
            continue
        rows.add((parts[0], parts[1].lstrip("v"), lic.strip() or "UNKNOWN"))
    return sorted(rows)


def js_deps():
    data = json.loads(run("pnpm", "-C", "ui", "licenses", "list", "--prod", "--json"))
    rows = set()
    for lic, pkgs in data.items():
        for p in pkgs:
            for v in p["versions"]:
                rows.add((p["name"], v, lic))
    # Svelte is a devDependency but its runtime is compiled into the UI bundle.
    svelte = json.loads(run("pnpm", "-C", "ui", "licenses", "list", "--json"))
    for lic, pkgs in svelte.items():
        for p in pkgs:
            if p["name"] == "svelte":
                for v in p["versions"]:
                    rows.add((p["name"], v, lic))
    return sorted(rows)


LICENSE_FILE = re.compile(r"^(LICEN[CS]E|COPYING|UNLICENSE|NOTICE)([-_.].*)?$", re.I)


def license_files(directory):
    """License and NOTICE files at the top level of a package directory (sorted, no dirs)."""
    return [f for f in sorted(Path(directory).iterdir())
            if f.is_file() and LICENSE_FILE.match(f.name)]


def rust_dirs():
    """Map (name, version) to the crate source directory using `cargo metadata`."""
    meta = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked",
                          "--filter-platform", "aarch64-apple-darwin"))
    return {(p["name"], p["version"]): Path(p["manifest_path"]).parent for p in meta["packages"]}


def js_dirs():
    data = json.loads(run("pnpm", "-C", "ui", "licenses", "list", "--json"))
    out = {}
    for pkgs in data.values():
        for p in pkgs:
            for v, path in zip(p["versions"], p["paths"]):
                out[(p["name"], v)] = Path(path)
    return out


def collect_texts(rows, dirs, by_body, missing):
    for name, version, _lic in rows:
        d = dirs.get((name, version))
        files = license_files(d) if d and d.exists() else []
        if not files:
            missing.append(f"{name} {version}")
        for f in files:
            body = f.read_text(errors="replace").strip()
            by_body.setdefault(body, []).append(f"{name} {version}")


def license_texts(rust, js):
    by_body, missing = {}, []
    collect_texts(rust, rust_dirs(), by_body, missing)
    collect_texts(js, js_dirs(), by_body, missing)
    parts = []
    for body, pkgs in sorted(by_body.items(), key=lambda kv: (-len(kv[1]), sorted(kv[1])[0])):
        parts.append("### " + ", ".join(sorted(set(pkgs))) + "\n\n````text\n" + body + "\n````")
    note = ""
    if missing:
        note = ("\nThese packages ship no license file in their published source; their license "
                "is the SPDX expression listed in the tables above: "
                + ", ".join(sorted(set(missing))) + ".\n")
    return "\n\n".join(parts) + "\n" + note


def table(rows):
    lines = ["| Package | Version | License |", "|---|---|---|"]
    lines += [f"| {n} | {v} | {l} |" for n, v, l in rows]
    return "\n".join(lines)


def main():
    url = f"https://raw.githubusercontent.com/ggml-org/llama.cpp/{TAG}/LICENSE"
    llama = urllib.request.urlopen(url).read().decode().strip()
    rust, js = rust_deps(), js_deps()
    doc = f"""# Third-party notices

Nido is licensed under MIT OR Apache-2.0 (see `LICENSE-MIT` and `LICENSE-APACHE`).
It bundles or links the following third-party software.

## llama.cpp (inference sidecar)

Nido ships the `llama-server` binary, built from llama.cpp tag `{TAG}`
(<https://github.com/ggml-org/llama.cpp/tree/{TAG}>), unmodified, with Metal enabled and
OpenSSL disabled. llama.cpp is licensed under the MIT License:

```text
{llama}
```

## Rust dependencies ({len(rust)})

Production dependencies of the desktop app for `aarch64-apple-darwin`, generated with
`cargo tree` by `scripts/gen-notices.py`. The license of each crate applies; where a crate
offers several licenses ("A OR B") you may choose either. The full license texts and
copyright notices are reproduced in "License texts" below. Crates under MPL-2.0 (for example `selectors`, `cssparser`) are
used unmodified; their source is available from crates.io.

{table(rust)}

## JavaScript dependencies ({len(js)})

Runtime dependencies compiled into the user interface bundle, generated with `pnpm licenses`
by `scripts/gen-notices.py`.

{table(js)}

## License texts

The license and notice files of the packages above, verbatim. Each text lists the packages it
applies to.

{license_texts(rust, js)}"""
    (ROOT / "THIRD_PARTY_NOTICES.md").write_text(doc)
    print(f"wrote THIRD_PARTY_NOTICES.md: {len(rust)} crates, {len(js)} npm packages")


if __name__ == "__main__":
    sys.exit(main())
