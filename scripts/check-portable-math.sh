#!/usr/bin/env bash
# Fail if a built program still takes an inexact f64 maths function from the
# system library: its results would then depend on the machine.
#   scripts/check-portable-math.sh target/release/island
set -euo pipefail
symbols="$(objdump -T "${1:?usage: check-portable-math.sh <binary>}")"
# A tool that printed nothing useful must not read as a pass.
grep -q 'GLIBC' <<<"$symbols" || { echo "$1: no dynamic symbols to check" >&2; exit 2; }
found="$(awk '/\*UND\*/ {print $NF}' <<<"$symbols" \
  | grep -Ex '(exp|exp2|exp10|expm1|log|log1p|log2|log10|sin|cos|sincos|tan|asin|acos|atan|atan2|sinh|cosh|tanh|asinh|acosh|atanh|cbrt|hypot|pow)' || true)"
if [ -n "$found" ]; then
  echo "$1 takes these from the system maths library:" $found >&2
  exit 1
fi
echo "$1 uses only its own maths functions"
