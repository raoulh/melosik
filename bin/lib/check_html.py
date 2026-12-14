#!/usr/bin/env python3
"""Tag balance of a hand-edited page: an unclosed <div> or <g> silently swallows what follows.

Usage: check_html.py <page.html>
"""
import html.parser
import sys

TAGS = {"div", "section", "article", "figure", "svg", "g", "table", "ul", "ol", "details"}


class Checker(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.stack, self.errors = [], []

    def handle_starttag(self, tag, attrs):
        if tag in TAGS:
            self.stack.append((tag, self.getpos()[0]))

    def handle_startendtag(self, tag, attrs):
        pass  # <g/> and friends open nothing

    def handle_endtag(self, tag):
        if tag not in TAGS:
            return
        line = self.getpos()[0]
        if self.stack and self.stack[-1][0] == tag:
            self.stack.pop()
            return
        opened = f", <{self.stack[-1][0]}> ouvert ligne {self.stack[-1][1]}" if self.stack else ""
        self.errors.append(f"ligne {line} : </{tag}> inattendu{opened}")
        for i in range(len(self.stack) - 1, -1, -1):
            if self.stack[i][0] == tag:
                del self.stack[i:]
                break


def main():
    page = sys.argv[1]
    c = Checker()
    with open(page, encoding="utf-8") as fh:
        c.feed(fh.read())
    c.close()
    c.errors += [f"ligne {line} : <{tag}> jamais fermé" for tag, line in c.stack]
    for e in c.errors:
        print(f"{page}: {e}")
    print(f"{len(c.errors)} erreur(s) de balisage" if c.errors else "balisage : ok")
    sys.exit(1 if c.errors else 0)


if __name__ == "__main__":
    main()
