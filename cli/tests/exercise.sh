#!/usr/bin/env bash
# Exercises every command of a built `rattlejson`, whichever compiler built it,
# and checks it on JSONTestSuite.
#
#     bash cli/tests/exercise.sh target/release/rattlejson
set -eu
r=$(realpath "$1")
suite=$(realpath "$(dirname "$0")/../../tests/data/JSONTestSuite/test_parsing")
folder=$(mktemp -d)
# Git Bash on Windows would turn the pointer /id into a path.
export MSYS2_ARG_CONV_EXCL=/id
trap 'rm -rf "$folder"' EXIT
cd "$folder"

printf '[1, 2,]' > bad.json
printf '{"b": [1.50, 1e2], "a": {"z": null}, "id": 12345678901234567890}' > ok.json
"$r" check ok.json
if "$r" check bad.json; then exit 1; fi
"$r" check --format json bad.json > report.json || true
grep -q '"code": "trailing-comma"' report.json
test "$("$r" fmt --compact --sort-keys ok.json)" = '{"a":{"z":null},"b":[1.50,1e2],"id":12345678901234567890}'
test "$("$r" canon ok.json)" = '{"a":{"z":null},"b":[1.5,100],"id":12345678901234567000}'
test "$("$r" get /id ok.json)" = '12345678901234567890'
test "$("$r" fix bad.json 2>/dev/null)" = '[1, 2]'
printf '[{"op":"add","path":"/c","value":true}]' > p.json
test "$("$r" patch --compact p.json ok.json)" = '{"b":[1.50,1e2],"a":{"z":null},"id":12345678901234567890,"c":true}'
# Equal by value: no differences, exit 0.
printf '{"id": 12345678901234567890, "a": {"z": null}, "b": [1.5, 100]}' > same.json
test "$("$r" diff --compact ok.json same.json)" = '[]'
# A real difference: exit 1 with the patch.
printf '{"b": [1.5, 100], "a": {"z": 0}, "id": 12345678901234567891}' > other.json
set +e; out=$("$r" diff --compact ok.json other.json); status=$?; set -e
test "$status" = 1
test "$out" = '[{"op":"replace","path":"/a/z","value":0},{"op":"replace","path":"/id","value":12345678901234567891}]'
echo '{"a":1}' | "$r" check -

accepted=0
for f in "$suite"/y_*; do
  "$r" check "$f" > /dev/null 2>&1 || { echo "refused $f"; exit 1; }
  accepted=$((accepted + 1))
done
refused=0
for f in "$suite"/n_*; do
  # 1 is a refusal. Anything else, such as a crash, isn't.
  status=0; "$r" check "$f" > /dev/null 2>&1 || status=$?
  test "$status" = 1 || { echo "status $status for $f"; exit 1; }
  refused=$((refused + 1))
done
test "$accepted" -ge 95 && test "$refused" -ge 188
echo "Every command works. JSONTestSuite: accepted $accepted valid files and refused $refused invalid ones."
