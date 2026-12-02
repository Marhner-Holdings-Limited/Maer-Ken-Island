# Repository tooling

[Repository](../README.md) · [Testing](../docs/TESTING.md)

Run `python3 scripts/check-repository.py` from the root to verify workspace boundaries and local landing-page destinations. Run `python3 -m unittest discover -s scripts/tests -v` for the Python tool suite.

The [CI workflow](../.github/workflows/ci.yml) runs additional packaging, rendering and reference-pack checks. Read [upstream sync rules](../UPSTREAM.md) before running sync in apply mode.
