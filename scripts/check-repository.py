#!/usr/bin/env python3
"""Check reviewed Cargo dependency edges and the maintained docs entry points."""
import json
from pathlib import Path
import re
import subprocess
import sys
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]

# Production edges; test-only edges are checked independently.
PRODUCTION = {
    "mk_core": set(),
    "mk_interventions": set(),
    "mk_island": {"mk_core"},
    "mk_engine": {"mk_core", "mk_interventions", "mk_island"},
    "mk_island_api": set(),
    "mk_island_client": {"mk_island_api"},
    "mk_civilisation": {"mk_core", "mk_island_api"},
    "island_preview": {"mk_core", "mk_engine", "mk_island"},
    "island": {"island_preview", "mk_core", "mk_engine", "mk_interventions",
               "mk_island", "mk_island_api", "mk_island_client"},
    "island_ui": {"island", "mk_engine", "mk_island_api", "mk_island_client"},
}
TEST_ONLY = {"island_ui": {"mk_island"}}
LANDINGS = (
    "README.md", "AGENTS.md", "CONTRIBUTING.md", "SECURITY.md",
    "docs/README.md", "docs/architecture/repository.md",
    "docs/architecture/decisions/0001-workspace-boundaries.md",
    "docs/development.md", "docs/operations.md", "docs/agents/onboarding.md",
    "docs/documentation-style.md", "services/computer-service/README.md",
    "deploy/README.md", "scripts/README.md",
)


def check_workspace(metadata):
    errors = []
    members = set(metadata["workspace_members"])
    packages = [p for p in metadata["packages"] if p["id"] in members]
    names = {p["name"] for p in packages}
    for name in sorted(names - PRODUCTION.keys()):
        errors.append(f"{name}: workspace member without an architecture policy")
    for name in sorted(PRODUCTION.keys() - names):
        errors.append(f"{name}: stale workspace policy")
    manifests = {p["name"]: Path(p["manifest_path"]).parent.resolve()
                 for p in packages if "manifest_path" in p}
    for package in packages:
        name = package["name"]
        allowed = PRODUCTION.get(name, set())
        for dep in package["dependencies"]:
            if not dep.get("path"):
                continue
            kind = dep["kind"] or "normal"
            permitted = allowed | TEST_ONLY.get(name, set()) if kind == "dev" else allowed
            if dep["name"] not in permitted:
                errors.append(f"{name}: unreviewed {kind} path dependency on {dep['name']}")
            elif manifests and Path(dep["path"]).resolve() != manifests.get(dep["name"]):
                errors.append(f"{name}: {dep['name']} does not resolve to its workspace directory")
    return errors


def check_document(root, document):
    path = root / document
    if not path.is_file():
        return [f"{document}: required document missing"]
    errors = []
    # Maintained pages use inline Markdown links and quoted HTML asset sources.
    markdown = re.sub(r"(?ms)^ *(`{3,}|~{3,})[^\n]*\n.*?^ *\1 *$", "",
                      path.read_text(encoding="utf-8"))
    targets = re.findall(r'\]\(\s*(<[^>]+>|[^\s)]+)', markdown)
    targets += re.findall(r"""\b(?:src|href)=["']([^"']+)["']""", markdown)
    for raw in targets:
        ref = urlsplit(raw.strip("<>"))
        if ref.scheme or ref.netloc or not ref.path:
            continue
        target = (path.parent / unquote(ref.path)).resolve()
        if not target.is_relative_to(root) or not target.exists():
            errors.append(f"{document}: invalid local target {raw}")
    return errors


def main():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=ROOT, text=True,
    ))
    errors = check_workspace(metadata)
    documents = list(LANDINGS)
    for package in metadata["packages"]:
        if package["id"] in metadata["workspace_members"]:
            directory = Path(package["manifest_path"]).parent.relative_to(ROOT)
            documents.append(directory / "README.md")
    for document in documents:
        errors.extend(check_document(ROOT, document))
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"Repository contracts passed ({len(documents)} landing pages).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
