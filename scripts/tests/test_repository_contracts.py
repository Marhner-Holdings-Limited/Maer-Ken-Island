"""Regression coverage for the policy checker without Cargo or network access."""
import importlib.util
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location(
    "repository_contracts", Path(__file__).resolve().parents[1] / "check-repository.py"
)
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)


class RepositoryContracts(unittest.TestCase):
    def test_production_cannot_use_a_test_only_edge(self):
        packages = [{"id": name, "name": name, "dependencies": []}
                    for name in CHECK.PRODUCTION]
        ui = next(package for package in packages if package["name"] == "island_ui")
        edge = {"name": "mk_island", "path": "/local", "kind": "dev"}
        ui["dependencies"].append(edge)
        metadata = {"packages": packages, "workspace_members": list(CHECK.PRODUCTION)}
        self.assertEqual(CHECK.check_workspace(metadata), [])
        edge["kind"] = "build"
        self.assertEqual(CHECK.check_workspace(metadata), [
            "island_ui: unreviewed build path dependency on mk_island"
        ])

    def test_unregistered_member_fails(self):
        metadata = {"packages": [{"id": "new", "name": "new", "dependencies": []}],
                    "workspace_members": ["new"]}
        self.assertIn("new: workspace member without an architecture policy",
                      CHECK.check_workspace(metadata))

    def test_missing_destination_and_escape(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            (root / "page.md").write_text(
                '[good](page.md#heading) [bad](missing.md)\n'
                '<img src="../escape.svg">\n'
                '```md\n[example](not-a-real-file.md)\n```\n',
                encoding="utf-8",
            )
            self.assertEqual(CHECK.check_document(root, "page.md"), [
                "page.md: invalid local target missing.md",
                "page.md: invalid local target ../escape.svg",
            ])
