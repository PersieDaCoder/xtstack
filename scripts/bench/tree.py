import json, os, re, statistics, subprocess, sys, tempfile
from collections import defaultdict

def ps_rows():
    text = subprocess.run(["ps", "-axo", "pid=,ppid=,command="], capture_output=True, text=True).stdout
    rows = []
    for line in text.splitlines():
        parts = line.strip().split(None, 2)
        if len(parts) >= 2 and parts[0].isdigit() and parts[1].isdigit():
            rows.append((int(parts[0]), int(parts[1]), parts[2] if len(parts) > 2 else ""))
    return rows

def marked(prefix, marker):
    return [pid for pid, _, cmd in ps_rows() if cmd.startswith(prefix) and marker in cmd]

def root_of(prefix, marker):
    rows = ps_rows()
    found = [pid for pid, _, cmd in rows if cmd.startswith(prefix) and marker in cmd and "--type=" not in cmd]
    return min(found) if found else 0

def footprint(pids):
    total, failed = 0, 0
    cmds = {pid: cmd for pid, _, cmd in ps_rows()}
    log = os.environ.get("FP_LOG")
    with tempfile.TemporaryDirectory() as d:
        for pid in pids:
            f = os.path.join(d, "fp.json")
            data = None
            for _ in range(3):
                subprocess.run(["footprint", "-j", f, "-p", str(pid)], capture_output=True)
                if os.path.exists(f):
                    with open(f) as fh:
                        data = json.load(fh)
                    os.remove(f)
                    break
            if data is None:
                failed += 1
                continue
            got = sum(p.get("footprint", 0) for p in data.get("processes", []))
            total += got
            if log:
                m = re.search(r"--type=(\S+)", cmds.get(pid, ""))
                with open(log, "a") as lf:
                    lf.write(f"{pid}\t{got}\t{m.group(1) if m else 'main'}\n")
    return total, failed

def top(path, pids=()):
    rows, whole = {}, 0.0
    for line in open(path, errors="replace"):
        s = line.strip()
        m = re.match(r"CPU usage: ([\d.]+)% user, ([\d.]+)% sys", s)
        if m:
            whole = float(m.group(1)) + float(m.group(2))
        elif s.startswith("PID"):
            rows = {}
        else:
            parts = s.split(None, 4)
            if len(parts) == 5 and parts[0].isdigit():
                nums = [int(x) for x in parts[2].split("/") if x.isdigit()]
                rows[int(parts[0])] = (float(parts[1]), max(nums) if nums else 0)
    cpu = sum(rows[p][0] for p in pids if p in rows)
    th = sum(rows[p][1] for p in pids if p in rows)
    return cpu, th, whole

def net(pids):
    text = subprocess.run(["nettop", "-P", "-L", "1", "-x", "-J", "bytes_in,bytes_out"], capture_output=True, text=True).stdout
    bi = bo = 0
    for line in text.splitlines():
        parts = line.split(",")
        if len(parts) < 3 or "." not in parts[0]:
            continue
        tail = parts[0].rsplit(".", 1)[1]
        if tail.isdigit() and int(tail) in pids:
            bi += int(parts[1] or 0)
            bo += int(parts[2] or 0)
    return bi, bo

def vmused():
    text = subprocess.run(["vm_stat"], capture_output=True, text=True).stdout
    page = int(re.search(r"page size of (\d+)", text).group(1))
    def pages(label):
        m = re.search(label + r":\s+(\d+)", text)
        return int(m.group(1)) if m else 0
    return (pages("Pages active") + pages("Pages wired down") + pages("Pages occupied by compressor")) * page

def summary(path):
    data, units = defaultdict(list), {}
    for line in open(path):
        p = line.rstrip("\n").split("\t")
        if len(p) != 5:
            continue
        scen, _, metric, value, unit = p
        try:
            v = float(value)
        except ValueError:
            continue
        data[(scen, metric)].append(v)
        units[(scen, metric)] = unit
    scale = {"bytes": 1 / 1048576, "kb": 1 / 1024}
    for key in sorted(data):
        unit = units[key]
        f = scale.get(unit, 1)
        vals = [v * f for v in data[key]]
        shown = {"bytes": "MB", "kb": "MB"}.get(unit, unit)
        print("\t".join([key[0], key[1], str(len(vals)), f"{statistics.median(vals):.2f}", f"{min(vals):.2f}", f"{max(vals):.2f}", shown]))

def main(argv):
    cmd, args = argv[1], argv[2:]
    if cmd == "marked":
        print(" ".join(str(p) for p in marked(args[0], args[1])))
    elif cmd == "root":
        print(root_of(args[0], args[1]))
    elif cmd == "footprint":
        total, failed = footprint([int(a) for a in args])
        print(f"{total} {failed}")
    elif cmd == "top":
        cpu, th, whole = top(args[0], [int(a) for a in args[1:]])
        print(f"{cpu:.1f} {th} {whole:.1f}")
    elif cmd == "net":
        bi, bo = net(set(int(a) for a in args))
        print(f"{bi} {bo}")
    elif cmd == "vmused":
        print(vmused())
    elif cmd == "summary":
        summary(args[0])

if __name__ == "__main__":
    main(sys.argv)
