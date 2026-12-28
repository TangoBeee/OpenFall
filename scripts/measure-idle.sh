#!/bin/sh
# Measures memory footprint, CPU time, and wakeups/sec over 60 s for running Openfall processes:
#   bar    (OpenfallUI)
#   helper (openfall-runner)
#   engine (openfall)
# Watches running processes only; starts nothing by itself.
#
# Usage:
#   sh scripts/measure-idle.sh [idle|listening|working|all] [seconds]
# Defaults: mode=all, seconds=60.

set -eu

mode="${1:-all}"
seconds="${2:-60}"

case "$mode" in
  idle|listening|working|all) ;;
  *)
    echo "Usage: $0 [idle|listening|working|all] [seconds]" >&2
    exit 2
    ;;
esac

case "$seconds" in
  ''|*[!0-9]*)
    echo "seconds must be a positive integer" >&2
    exit 2
    ;;
esac
if [ "$seconds" -le 0 ]; then
  echo "seconds must be > 0" >&2
  exit 2
fi

if [ "$(uname -s)" != "Darwin" ]; then
  echo "scripts/measure-idle.sh is for macOS (uses top -stats mem,idlew)." >&2
  exit 1
fi

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/openfall-measure.XXXXXX")
trap 'rm -rf "$tmpdir"' EXIT

snapshot_ps() {
  out="$1"
  : > "$out"
  for spec in "bar:OpenfallUI" "helper:openfall-runner" "engine:openfall"; do
    role="${spec%%:*}"
    name="${spec#*:}"
    pids=$(pgrep -x "$name" 2>/dev/null || true)
    for pid in $pids; do
      line=$(ps -o pid=,time=,rss= -p "$pid" 2>/dev/null | head -1 || true)
      [ -n "$line" ] && printf '%s %s\n' "$role" "$line" >> "$out"
    done
  done
}

measure_phase() {
  phase="$1"
  label="$2"
  echo ""
  echo "=== $label (${seconds}s) ==="
  snapshot_ps "$tmpdir/start.ps"

  # top -l 2 -s <seconds> waits <seconds> between sample 1 and sample 2; sample 2 carries
  # physical footprint (mem) and delta idle wakeups (idlew) over the interval.
  top -l 2 -s "$seconds" -stats pid,mem,idlew > "$tmpdir/top.txt" 2>/dev/null || true

  snapshot_ps "$tmpdir/end.ps"

  awk -v secs="$seconds" '
    function parse_time(t,    n, a) {
      n = split(t, a, ":")
      if (n == 3) return a[1] * 3600 + a[2] * 60 + a[3]
      if (n == 2) return a[1] * 60 + a[2]
      return t + 0
    }
    function parse_mem_mib(s,    v, u) {
      gsub(/[+-]$/, "", s)
      if (s ~ /[Gg]$/) { sub(/[Gg]$/, "", s); return (s + 0) * 1024.0 }
      if (s ~ /[Mm]$/) { sub(/[Mm]$/, "", s); return s + 0.0 }
      if (s ~ /[Kk]$/) { sub(/[Kk]$/, "", s); return (s + 0.0) / 1024.0 }
      if (s ~ /[Bb]$/) { sub(/[Bb]$/, "", s); return (s + 0.0) / 1048576.0 }
      return s + 0.0
    }
    function parse_num(s) {
      gsub(/[^0-9.]/, "", s)
      return s + 0.0
    }
    FILENAME == ARGV[1] {
      role = $1; pid = $2; t = parse_time($3)
      start_cpu[pid] = t
      start_role[pid] = role
      next
    }
    FILENAME == ARGV[2] {
      if ($1 == "PID") { sample++; next }
      if (sample == 2 && $1 ~ /^[0-9]+$/) {
        top_mem[$1] = parse_mem_mib($2)
        top_idlew[$1] = parse_num($3)
      }
      next
    }
    FILENAME == ARGV[3] {
      role = $1; pid = $2; t = parse_time($3); rss_kb = $4 + 0.0
      end_role[pid] = role
      count[role]++
      delta = (pid in start_cpu) ? (t - start_cpu[pid]) : t
      if (delta < 0) delta = 0
      cpu_sum[role] += delta
      if (pid in top_mem) {
        mem_sum[role] += top_mem[pid]
      } else {
        mem_sum[role] += rss_kb / 1024.0
      }
      if (pid in top_idlew) {
        wake_sum[role] += top_idlew[pid]
      }
      next
    }
    END {
      printf "%-10s %-6s %15s %14s %12s\n", "Process", "PIDs", "Footprint (MiB)", "CPU time (s)", "Wakeups/s"
      roles[1] = "bar"; roles[2] = "helper"; roles[3] = "engine"
      for (i = 1; i <= 3; i++) {
        r = roles[i]
        c = count[r] + 0
        if (c == 0) {
          printf "%-10s %-6d %15s %14s %12s\n", r, 0, "-", "-", "-"
        } else {
          printf "%-10s %-6d %15.1f %14.2f %12.2f\n", r, c, mem_sum[r], cpu_sum[r], wake_sum[r] / secs
        }
      }
    }
  ' "$tmpdir/start.ps" "$tmpdir/top.txt" "$tmpdir/end.ps"
}

run_or_prompt() {
  phase="$1"
  label="$2"
  hint="$3"
  if [ "$mode" = "all" ]; then
    echo ""
    printf 'Ready for "%s" (%s)? Press Enter to measure for %ss... ' "$label" "$hint" "$seconds"
    read -r _
  fi
  measure_phase "$phase" "$label"
}

case "$mode" in
  idle)
    measure_phase idle "idle"
    ;;
  listening)
    measure_phase listening "listening in silence"
    ;;
  working)
    measure_phase working "working"
    ;;
  all)
    run_or_prompt idle "idle" "bar open, not listening, no task running"
    run_or_prompt listening "listening in silence" "listening on, quiet room, no task running"
    run_or_prompt working "working" "running a normal task"
    ;;
esac
