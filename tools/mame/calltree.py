# Summarise a MAME "trace" file (capture.lua NCV2_TRACE) as a call tree.
# usage: python3 tools/mame/calltree.py TRACE_FILE MAX_DEPTH
import re, sys, collections
path, maxdepth = sys.argv[1], int(sys.argv[2])
line_re = re.compile(r"^([0-9A-F]{6}): (\S+)\s*(.*)$")
depth = 0; out = []; counts = collections.Counter(); last = None
for raw in open(path):
    m = line_re.match(raw.strip())
    if not m:
        if "interrupted" in raw: out.append("  " * depth + raw.strip()); depth += 1
        continue
    pc, op, args = m.groups()
    if op.startswith(("jsr", "bsr")):
        tgt = re.search(r"\$([0-9a-f]+)", args)
        t = tgt.group(1) if tgt else args
        counts[t] += 1
        if depth < maxdepth:
            key = (depth, pc, t)
            if key != last: out.append("  " * depth + f"{pc} -> {t}")
            last = key
        depth += 1
    elif op in ("rts", "rte", "rtr"):
        depth = max(0, depth - 1)
print("\n".join(out))
print("--- most called:", counts.most_common(25))
