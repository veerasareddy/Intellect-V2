#!/bin/bash
# interrupt.sh <installer> <signal> <line> <seconds>: starts the smoke test as a terminal would, and
# ends it so many seconds after that line. Then it says what is left.
installer=$1 signal=$2 line=$3 pause=$4
out=$(mktemp)
echo "######## $signal, $pause s after \"$line\": $installer"

left() {
  ps -axo pid=,ppid=,pgid=,command= |
    grep -E 'intellect-smoke|intellect-v2|Intellect V2\.app|xtask smoke|== look|nettop|WebKit' |
    grep -vE 'grep|interrupt\.sh|dbus-run-session|xvfb-run|/System/|MobileAsset' | cut -c1-200
  ls -d "${TMPDIR:-/tmp}"/intellect-smoke-* 2>/dev/null
  mount | grep intellect-smoke
  if command -v dpkg-query > /dev/null; then
    dpkg-query --show --showformat='package ${Package} ${Status}\n' intellect-v2 2>/dev/null
  fi
}

# With this a job has a group of processes of its own, as in a terminal.
set -m
cargo xtask smoke "$installer" > "$out" 2>&1 &
job=$!
until grep -qF "$line" "$out" || ! kill -0 "$job" 2>/dev/null; do sleep 0.05; done
sleep "$pause"
echo "## before"
left
second=$(ls -d "${TMPDIR:-/tmp}"/intellect-smoke-* | head -1)
second=${second##*-}
case $signal in
INT) kill -s INT -- "-$job" ;;
FIRST) kill -s KILL "$job" ;;
SECOND) kill -s KILL "$second" ;;
esac
wait "$job"
echo "## the first process ended with $?"
for seconds in $(seq 0 90); do
  now=$(left)
  [ -n "$now" ] || break
  sleep 1
done
echo "## after $seconds s: ${now:-nothing is left}"
echo "## what it said"
cut -c1-300 "$out" | grep -v '^  '
[ -z "$now" ]
