"""Rebuild the seven v1.1.1 production workbench files from the public sources."""
import argparse
import hashlib
import json
from pathlib import Path

STYLES = (
    "screen_r1_tokens.css", "workbench.css", "cleanup/shell.css",
    "display_locale.css", "proof_source_inspection.css", "inquiry_flow.css",
)
STARTER = "e2c7da7f492d250e7ce840559bc2a1fb8de8a8b3191307c267e087bb2a41fa28"
MOBILE_PREVIEW = "a37d2eb36d5fd1f4738862956ab0ed6c8bd55f064885cd970de731a44256b1af"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def replace_once(body, old, new):
    if body.count(old) != 1:
        raise ValueError(f"Expected one placeholder: {old!r}")
    return body.replace(old, new)


def assemble(source):
    styles = [source.joinpath(name).read_bytes() for name in STYLES]
    css = (source / "screen_r1.css").read_bytes()
    combined = b"\n".join([*styles, css])
    fingerprint = f"first-screen.{sha(combined)[:16]}.css"
    page = (source / "index.html").read_bytes()
    page = replace_once(page, b"<head>", b'<head>\n  <link rel="canonical" href="https://www.ddonilang.org/ui/workbench/">')
    wasm_url = f"/ui/wasm/fixed/ddonirang_tool_bg.{STARTER}.wasm"
    page = replace_once(page, b"__SEAMGRIM_STARTER_WASM_URL__", wasm_url.encode())
    if page.count(b"__SEAMGRIM_STARTER_WASM_SHA256__") != 2:
        raise ValueError("Expected two starter-runtime fingerprint placeholders")
    page = page.replace(b"__SEAMGRIM_STARTER_WASM_SHA256__", STARTER.encode())
    page = replace_once(page, b'href="./workbench.css"', f'href="./{fingerprint}"'.encode())
    published = {
        "screen_r1.css": css,
        "workbench.js": (source / "workbench.js").read_bytes(),
        fingerprint: combined,
        "index.html": page,
    }
    inputs = {f"ui/workbench/{name}": sha(data) for name, data in published.items()}
    recipe = json.dumps({"parent": MOBILE_PREVIEW, "paths": inputs}, sort_keys=True, separators=(",", ":"))
    release = sha(recipe.encode()).encode()
    flow = (source / "learning_web_flow.mjs").read_bytes()
    published["learning_web_flow.mjs"] = replace_once(flow, b"__SEAMGRIM_WEB_RELEASE_SHA256__", release)
    published["web-release.txt"] = release + b"\n"
    published["workbench.css"] = styles[1]
    return published


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    source = Path(__file__).resolve().parents[1] / "ui" / "workbench"
    args.output.mkdir(parents=True, exist_ok=False)
    for name, data in assemble(source).items():
        (args.output / name).write_bytes(data)


if __name__ == "__main__":
    main()
