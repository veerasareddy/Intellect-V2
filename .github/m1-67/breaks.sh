#!/bin/bash
# The wrong changes that only the test for Linux can catch: `nothing_is_left_when_the_test_is_…`.
# Each is made in the copy of this runner, has to fail that test, and is undone again.
smoke=xtask/src/smoke.rs started=xtask/src/smoke/started.rs
status=0
# An input that stays open, as in a terminal. At the end of its input the second process stops.
exec < <(exec sleep 3600)

run() { timeout 300 cargo test --locked --package xtask --test smoke -- nothing_is_left 2>&1; }

# broken <name> <file> <sed script>
broken() {
  echo "######## $1"
  sed -i "$3" "$2"
  if git diff --quiet; then
    echo "## the change did not take"
    status=1
    return
  fi
  git diff --unified=0 | grep '^[-+] '
  run > out.txt
  ended=$?
  grep -E '^error|panicked at|^(INT|KILL): |^test result|assertion' out.txt | cut -c1-200
  if [ "$ended" = 101 ] && grep -q '^test result: FAILED' out.txt; then
    echo "## caught"
  else
    echo "## NOT caught, the test ended with $ended"
    status=1
  fi
  git checkout --quiet -- "$2"
  pkill -f intellect-interrupt- || true
  rm -rf /tmp/intellect-interrupt-*
}

echo '######## without a change: has to pass'
run | grep '^test result: ok. 1 passed' || status=1

broken 'a program may read what the second process waits at' "$started" \
  '/command\.stdin(Stdio::null());/d'
broken 'the first process closes the input at once' "$smoke" \
  's/let _open = second\.stdin\.take();/drop(second.stdin.take());/'
broken 'the second process does not notice the end of the first' "$smoke" \
  's/first_ended\.store(true, SeqCst);/first_ended.store(false, SeqCst);/'
broken 'the second process is in the group of the first' "$smoke" \
  's/^    group_of_its_own(&mut second);$//'
broken 'there is no second process' "$smoke" \
  's/if env::var_os(SECOND)\.is_some() {/if env::var_os(SECOND).is_none() {/'
exit "$status"
