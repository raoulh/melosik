"""Checks the toml blocks of the config contract against the app.

usage: config_blocks.py <config.md> <printed defaults> <out dir>

The printed defaults must be one of the blocks, verbatim. Every other block is written to
<out dir>/example-<line>.toml for the caller to pass to --check-config. Fails, never skips,
when the doc, the defaults or the examples are missing.
"""

import pathlib
import re
import sys

BLOCK = re.compile(r"^```toml\n(.*?)^```$", re.MULTILINE | re.DOTALL)


def main(doc_path: str, defaults_path: str, out_dir: str) -> int:
    doc = pathlib.Path(doc_path).read_text()
    defaults = pathlib.Path(defaults_path).read_text()
    if not defaults.strip():
        print(f"FAILED: {defaults_path}: empty, --print-default-config printed nothing")
        return 1
    blocks = [(doc.count("\n", 0, m.start()) + 1, m.group(1)) for m in BLOCK.finditer(doc)]
    if not blocks:
        print(f"FAILED: {doc_path}: no toml block")
        return 1
    examples = [(line, text) for line, text in blocks if text != defaults]
    if len(examples) == len(blocks):
        print(f"FAILED: {doc_path}: the --print-default-config output is not one of its toml blocks")
        return 1
    if not examples:
        print(f"FAILED: {doc_path}: no example besides the defaults")
        return 1
    out = pathlib.Path(out_dir)
    for line, text in examples:
        (out / f"example-{line}.toml").write_text(text)
    print(f"summary: defaults found in {doc_path}, {len(examples)} examples written")
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 4:
        print(__doc__.strip().splitlines()[2], file=sys.stderr)
        sys.exit(2)
    sys.exit(main(*sys.argv[1:]))
