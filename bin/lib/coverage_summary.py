"""Prints the summary line of a cargo llvm-cov JSON report: coverage_summary.py <json> <min>."""

import json
import sys


def main() -> int:
    path, minimum = sys.argv[1], sys.argv[2]
    with open(path, encoding="utf-8") as f:
        lines = json.load(f)["data"][0]["totals"]["lines"]
    print(
        f"summary: coverage {lines['percent']:.1f}% of lines "
        f"({lines['covered']}/{lines['count']}), min {minimum}%"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
