#!/bin/bash
# Startet die Testumgebung: installiert netscan als Benutzer "tester" und
#   shell (Standard)  öffnet danach eine Shell als tester
#   demo              führt ein paar Befehle vor und beendet sich
#   test              führt nur "cargo test" aus (für deine Übungsaufgaben)
set -euo pipefail
SRC=/home/tester/netzscan
if [ ! -f "$SRC/Cargo.toml" ]; then
  echo "Source code is not mounted at $SRC – start with: docker compose run --rm netscan" >&2
  exit 1
fi
# Volumes können root gehören, wenn Docker sie neu anlegt.
chown tester:tester "$SRC/target" /usr/local/cargo/registry /home/tester/.local/state 2>/dev/null || true

as_tester() { su - tester -c "cd $SRC && $1"; }

if [ "${1:-shell}" = test ]; then
  as_tester "cargo test --workspace --no-fail-fast"
  exit $?
fi

echo "== cargo xtask install (as user tester) =="
as_tester "cargo xtask install --yes --prefix /usr/local --terminal ''"
echo
echo "== cargo xtask check =="
as_tester "cargo xtask check" || true

case "${1:-shell}" in
  demo)
    echo; echo "== netscan scan =="
    as_tester "netscan scan"
    echo; echo "== netscan find nas =="
    as_tester "netscan find nas"
    echo; echo "== netscan history =="
    as_tester "netscan history"
    ;;
  shell)
    echo
    echo "Shell as user 'tester'. Try: netscan (TUI, q quits) · netscan scan --stats · netscan find nas · cargo test -p netscan history"
    echo "Leave with: exit"
    exec su - tester -c "cd $SRC && exec bash -l"
    ;;
  *)
    echo "unknown mode: $1 (shell, demo, test)" >&2
    exit 2
    ;;
esac
