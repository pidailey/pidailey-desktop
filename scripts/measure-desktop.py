#!/usr/bin/env python3
"""Measure an already-running Pidailey native process by PID, plus descendants.

Run from a separate terminal during representative visible-idle and tray-idle
states. Does not inspect argv, connections, environment, or website contents.
This is an opt-in measurement, not application telemetry.
"""
import argparse
import json
import platform
import statistics
import subprocess
import time


def hms_seconds(value):
    days, clock = (value.split("-", 1) if "-" in value else ("0", value))
    parts = [float(part) for part in clock.split(":")]
    return float(days) * 86400 + sum(n * (60 ** i) for i, n in enumerate(reversed(parts)))


def sample():
    if platform.system() == "Windows":
        # Get-CimInstance only fixed fields; 100 ns kernel/user ticks.
        cmd = ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
               "Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,WorkingSetSize,KernelModeTime,UserModeTime | ConvertTo-Json -Compress"]
        rows = json.loads(subprocess.check_output(cmd, text=True, timeout=15))
        if isinstance(rows, dict):
            rows = [rows]
        result = {}
        for row in rows:
            try:
                result[int(row["ProcessId"])] = (int(row["ParentProcessId"]), int(row["WorkingSetSize"]) / 1048576,
                    (int(row["KernelModeTime"]) + int(row["UserModeTime"])) / 1e7)
            except (TypeError, ValueError, KeyError):
                continue
        return result
    result = {}
    output = subprocess.check_output(["ps", "-axo", "pid=,ppid=,rss=,time="], text=True, timeout=15)
    for line in output.splitlines():
        fields = line.split()
        if len(fields) != 4:
            continue
        try:
            result[int(fields[0])] = (int(fields[1]), int(fields[2]) / 1024, hms_seconds(fields[3]))
        except ValueError:
            continue
    return result


def tree(rows, root):
    if root not in rows:
        return {}
    selected = {root}
    while True:
        children = {pid for pid, row in rows.items() if row[0] in selected}
        if children <= selected:
            return {pid: rows[pid] for pid in selected}
        selected.update(children)


def metrics(previous, current, elapsed):
    if not current:
        raise RuntimeError("Root process absent; start Pidailey and supply its live PID.")
    # CPU percent of one core. New/exited children are excluded from the delta.
    cpu = sum(max(0, row[2] - previous[pid][2]) for pid, row in current.items() if pid in previous)
    return 100 * cpu / elapsed, sum(row[1] for row in current.values())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pid", required=True, type=int)
    parser.add_argument("--seconds", type=int, default=30, choices=range(5, 301))
    parser.add_argument("--interval", type=float, default=3.0)
    parser.add_argument("--state", choices=["visible-idle", "tray-idle", "startup"], required=True)
    args = parser.parse_args()
    if not 1 <= args.interval <= 30 or args.pid <= 0:
        parser.error("Require a positive PID and sampling interval 1–30 seconds.")
    previous = tree(sample(), args.pid)
    if not previous:
        parser.error("Pidailey root PID not found.")
    start = at = time.monotonic()
    first = at
    measurements = []
    while at - start < args.seconds:
        time.sleep(min(args.interval, max(0, args.seconds - (at - start))))
        current = tree(sample(), args.pid)
        now = time.monotonic()
        measurements.append(metrics(previous, current, now - at))
        previous, at = current, now
    cpu, rss = zip(*measurements)
    print(json.dumps({"state": args.state, "platform": platform.system(),
        "duration_seconds": round(at - first, 2), "samples": len(cpu),
        "cpu_percent_of_one_core_median": round(statistics.median(cpu), 2),
        "cpu_percent_of_one_core_peak": round(max(cpu), 2),
        "rss_mib_median": round(statistics.median(rss), 2), "rss_mib_peak": round(max(rss), 2),
        "limitations": "RSS sums shared memory and may overcount; external WebView processes are excluded; child start/exit CPU excluded. Startup samples after PID observation, not time-to-first-paint."}, indent=2))


if __name__ == "__main__":
    main()
