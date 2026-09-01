#!/usr/bin/env python3
"""easylist_convert.py - convert Adblock Plus filter lists to WebKitGTK
content-blocker JSON (task 4.2).

Scope (v1, per docs/ROADMAP.md 4.2): network blocking rules only.
Skipped: element hiding (##, #@#, #?#), procedural filters, rules with
$-options other than third-party / first-party (incl. domain=, script,
image, ...), and regexes that compile to match-everything.

Exception rules (@@...) are emitted FIRST as ignore-previous-rules so an
allowlisted URL escapes every later block rule regardless of order.

Usage:
  easylist_convert.py -o out.json easylist.txt [extra-rules.txt ...]
"""
import argparse, json, re, sys

SEP = r"[^a-z0-9_.%-]"  # ABP '^' separator class approximation

def rx(pattern: str) -> str:
    """ABP pattern -> ECMAScript regex matched against the full URL."""
    out = []
    if pattern.startswith("||"):
        out.append(r"^[a-z][a-z0-9+.-]*://([^/?#]*\.)?")
        pattern = pattern[2:]
    elif pattern.startswith("|"):
        out.append("^")
        pattern = pattern[1:]
    # split trailing '|' (right anchor) off first
    right = pattern.endswith("|")
    if right:
        pattern = pattern[:-1]
    i = 0
    while i < len(pattern):
        c = pattern[i]
        if c == "*":
            out.append(".*")
        elif c == "^":
            out.append(SEP)
        elif c.isalnum() or c in "_-%":
            out.append(c)
        else:
            out.append("\\" + c)
        i += 1
    if right:
        out.append("$")
    return "".join(out)

def rule_regex(body: str) -> str:
    return rx(body)

def convert(lines):
    stats = {"lines": 0, "block": 0, "exception": 0, "elemhide": 0,
             "options": 0, "invalid": 0, "generic": 0}
    blocks, ignores = [], []
    for raw in lines:
        line = raw.strip()
        stats["lines"] += 1
        if not line or line.startswith("!") or line.startswith("[Adblock"):
            continue
        if "##" in line or "#@#" in line or "#?#" in line or "#$#" in line \
                or "#%#" in line:
            stats["elemhide"] += 1
            continue
        exception = line.startswith("@@")
        body = line[2:] if exception else line
        opts = None
        if "$" in body:
            body, opts = body.split("$", 1)
        if not body:
            stats["invalid"] += 1
            continue
        trigger = {}
        if opts:
            parts = [o.strip() for o in opts.split(",") if o.strip()]
            allowed = True
            for o in parts:
                if o == "third-party":
                    trigger["load-type"] = ["third-party"]
                elif o in ("~third-party", "first-party"):
                    trigger["load-type"] = ["first-party"]
                else:
                    allowed = False
                    break
            if not allowed:
                stats["options"] += 1
                continue
        try:
            regex = rule_regex(body)
            compiled = re.compile(regex)
        except re.error:
            stats["invalid"] += 1
            continue
        # skip patterns that would match every URL (e.g. bare 'ad' wildcards)
        if compiled.match("https://a/b") and compiled.match("http://x/y/z"):
            stats["generic"] += 1
            continue
        if exception:
            ignores.append({"trigger": trigger or {"url-filter": "."},
                            "action": {"type": "ignore-previous-rules"},
                            "_re": regex})
        else:
            blocks.append({"trigger": dict(trigger, **{"url-filter": regex}),
                           "action": {"type": "block"}})
            stats["block"] += 1
    out = []
    for r in ignores:
        regex = r.pop("_re")
        r["trigger"] = {"url-filter": regex, **r["trigger"]}
        out.append(r)
        stats["exception"] += 1
    out.extend(blocks)
    return out, stats

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("-o", "--output", required=True)
    ap.add_argument("inputs", nargs="+")
    a = ap.parse_args()
    lines = []
    for path in a.inputs:
        with open(path, encoding="utf-8", errors="replace") as f:
            lines.extend(f)
    rules, stats = convert(lines)
    with open(a.output, "w", encoding="utf-8") as f:
        json.dump(rules, f, separators=(",", ":"))
    print(f"easylist_convert: wrote {len(rules)} rules to {a.output} "
          f"({stats})", file=sys.stderr)

if __name__ == "__main__":
    main()
