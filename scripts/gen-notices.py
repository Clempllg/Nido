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


def rust_meta():
    meta = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked",
                          "--filter-platform", "aarch64-apple-darwin"))
    return {(p["name"], p["version"]): {"authors": p.get("authors") or [],
                                       "repository": p.get("repository") or ""}
            for p in meta["packages"]}


def js_meta(path):
    try:
        pkg = json.loads((Path(path) / "package.json").read_text())
    except (OSError, ValueError):
        return {"authors": [], "repository": ""}
    author = pkg.get("author")
    if isinstance(author, dict):
        author = author.get("name")
    repo = pkg.get("repository")
    if isinstance(repo, dict):
        repo = repo.get("url", "")
    return {"authors": [author] if author else [], "repository": repo or ""}


def js_dirs():
    data = json.loads(run("pnpm", "-C", "ui", "licenses", "list", "--json"))
    out = {}
    for pkgs in data.values():
        for p in pkgs:
            for v, path in zip(p["versions"], p["paths"]):
                out[(p["name"], v)] = Path(path)
    return out


MIT_TEXT = """MIT License

Copyright (c) {holder}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""

BSD3_TEXT = """BSD 3-Clause License

Copyright (c) {holder}

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""


def choose_spdx(expr):
    """Pick one license of an SPDX expression ("A OR B"): MIT first, then Apache-2.0."""
    options = [o.strip(" ()") for o in re.split(r"\s+OR\s+", expr)]
    for preferred in ("MIT", "Apache-2.0", "BSD-3-Clause", "MPL-2.0"):
        if preferred in options:
            return preferred
    return options[0]


def fallback_text(spdx, holder, by_body):
    """Standard text for an SPDX id, or None when it is not bundled here."""
    if spdx == "MIT":
        return MIT_TEXT.format(holder=holder)
    if spdx == "BSD-3-Clause":
        return BSD3_TEXT.format(holder=holder)
    if spdx == "Apache-2.0":
        return (ROOT / "LICENSE-APACHE").read_text().strip()
    if spdx == "MPL-2.0":  # reuse the verbatim text shipped by another dependency
        for body in by_body:
            if "Mozilla Public License Version 2.0" in body[:300]:
                return body
    return None


def fallback_block(missing_rows, by_body):
    """Notices for packages that ship no license file: standard text of their SPDX id."""
    parts = []
    for name, version, lic, meta in missing_rows:
        spdx = choose_spdx(lic)
        authors = ", ".join(meta["authors"]) or f"the {name} authors"
        repo = f"\nRepository: {meta['repository']}" if meta["repository"] else ""
        text = fallback_text(spdx, authors, by_body)
        body = text if text else f"See the {spdx} license text at https://spdx.org/licenses/{spdx}.html"
        parts.append(f"### {name} {version}\n\nLicense file not shipped; standard text for "
                     f"{spdx} (declared: {lic}). Authors: {authors}.{repo}\n\n````text\n"
                     f"{body}\n````")
    return parts


def collect_texts(rows, dirs, by_body, missing):
    for name, version, lic in rows:
        d = dirs.get((name, version))
        files = license_files(d) if d and d.exists() else []
        if not files:
            missing.append((name, version, lic))
        for f in files:
            body = f.read_text(errors="replace").strip()
            by_body.setdefault(body, []).append(f"{name} {version}")


def license_texts(rust, js):
    by_body, missing = {}, []
    collect_texts(rust, rust_dirs(), by_body, missing)
    collect_texts(js, js_dirs(), by_body, missing)
    parts = []
    meta = rust_meta()
    jdirs = js_dirs()
    rust_set = {(n, v) for n, v, _ in rust}
    missing_rows = [(n, v, lic, meta.get((n, v)) if (n, v) in rust_set else js_meta(jdirs[(n, v)]))
                    for n, v, lic in missing]
    for body, pkgs in sorted(by_body.items(), key=lambda kv: (-len(kv[1]), sorted(kv[1])[0])):
        parts.append("### " + ", ".join(sorted(set(pkgs))) + "\n\n````text\n" + body + "\n````")
    parts += fallback_block(sorted(missing_rows, key=lambda r: r[0]), by_body)
    return "\n\n".join(parts) + "\n"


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
