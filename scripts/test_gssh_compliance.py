"""Regression checks for register validation and the optional disposition gate."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import gssh_compliance as compliance


class ComplianceGateTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.source = self.root / "crates/example"
        self.source.mkdir(parents=True)
        (self.source / "lib.rs").write_text("handoff::admit(source);", encoding="utf-8")
        self.register = self.root / "register.toml"
        self.row = {
            "id": "example", "source_root": "crates/example", "owner": "maintainers",
            "profile": "GSSH/4", "status": "implemented", "admitted_subset": "fixture",
            "refusal": "exact source ranges", "evidence": ["crates/example/lib.rs"],
        }

    def run_gate(self, data: dict, *args: str) -> tuple[int, str]:
        # Supply decoded rows to exercise types that valid TOML can encode as
        # well as invalid table members; filesystem checks still use real paths.
        self.register.write_text("", encoding="utf-8")
        output = io.StringIO()
        with patch.multiple(compliance, ROOT=self.root, REGISTER=self.register,
                            SCAN_ROOTS=((self.root / "crates", 2),)), \
                patch.object(compliance.tomllib, "loads", return_value=data), \
                contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            result = compliance.main(list(args))
        return result, output.getvalue()

    def test_valid_inventory_and_complete_disposition(self) -> None:
        for args in ((), ("--require-complete",)):
            code, output = self.run_gate({"consumer": [self.row]}, *args)
            self.assertEqual(code, 0, output)
            self.assertIn("1 Rust roots covered", output)

    def test_malformed_tables_and_field_types_report_failure(self) -> None:
        invalid_rows = [None, 7, "row", {**self.row, "id": ["example"]},
                        {**self.row, "status": {}}, {**self.row, "evidence": "path"},
                        {**self.row, "evidence": [42]},
                        {**self.row, "external_checkout": "true"}]
        for row in invalid_rows:
            with self.subTest(row=row):
                code, output = self.run_gate({"consumer": [row]})
                self.assertEqual(code, 1)
                self.assertIn("consumer row 1:", output)
        for consumers in ({}, "table", [], None):
            code, output = self.run_gate({"consumer": consumers})
            self.assertEqual(code, 1)
            self.assertIn("nonempty array of tables", output)

    def test_desktop_rows_require_window_controls_evidence(self) -> None:
        desktop = {**self.row, "desktop_target": True,
                   "window_controls": "crates/example/lib.rs"}
        for args in ((), ("--require-complete",)):
            code, output = self.run_gate({"consumer": [desktop]}, *args)
            self.assertEqual(code, 0, output)

        missing = {**desktop}
        del missing["window_controls"]
        code, output = self.run_gate({"consumer": [missing]})
        self.assertEqual(code, 1)
        self.assertIn("desktop_target rows must carry window_controls evidence", output)

        code, output = self.run_gate({"consumer": [{**desktop, "window_controls": "../outside/library"}]})
        self.assertEqual(code, 1)
        self.assertIn("window_controls escapes repository", output)

        code, output = self.run_gate({"consumer": [{**desktop, "window_controls": "crates/absent.gvi"}]})
        self.assertEqual(code, 1)
        self.assertIn("missing window_controls evidence", output)

        # Non-desktop rows keep the old behaviour with the field absent.
        code, output = self.run_gate({"consumer": [self.row]})
        self.assertEqual(code, 0, output)

    def test_desktop_target_and_window_controls_types_are_checked(self) -> None:
        for row in ({**self.row, "desktop_target": "true"},
                    {**self.row, "desktop_target": True, "window_controls": 7},
                    {**self.row, "desktop_target": True, "window_controls": ""}):
            with self.subTest(row=row):
                code, output = self.run_gate({"consumer": [row]})
                self.assertEqual(code, 1)
                self.assertIn("consumer row 1:", output)

    def test_named_window_control_gap_keeps_desktop_rows_partial(self) -> None:
        gap = {**self.row, "desktop_target": True, "status": "partial",
               "window_controls_gap": "assembly does not reach goya-ggm"}
        code, output = self.run_gate({"consumer": [gap]})
        self.assertEqual(code, 0, output)
        for row, message in (
            ({**gap, "status": "implemented"}, "keeps the row partial or blocked"),
            ({**gap, "window_controls": "crates/example/lib.rs"}, "are exclusive"),
            ({**gap, "window_controls_gap": ""}, "window_controls_gap must be a nonempty string"),
        ):
            with self.subTest(row=row):
                code, output = self.run_gate({"consumer": [row]})
                self.assertEqual(code, 1)
                self.assertIn(message, output)

    def gssh7_rows(self, compiler_source: str) -> list[dict]:
        compiler = self.root / "crates/compiler"
        runtime = self.root / "crates/runtime"
        for path in (compiler, runtime):
            path.mkdir(parents=True, exist_ok=True)
        (compiler / "lib.rs").write_text(compiler_source, encoding="utf-8")
        (runtime / "lib.rs").write_text("goya_lang::select_logic_set(i, t);", encoding="utf-8")
        return [
            self.row,
            {**self.row, "id": "compiler", "source_root": "crates/compiler",
             "profile": "GSSH/7", "logic_sets": "compile", "evidence": ["crates/compiler/lib.rs"]},
            {**self.row, "id": "runtime", "source_root": "crates/runtime",
             "profile": "GSSH/7-live", "logic_sets": "dispatch", "bridge": "compiler",
             "evidence": ["crates/runtime/lib.rs"]},
        ]

    def test_gssh7_logic_set_rows_match_their_source(self) -> None:
        verified = "admit_v7(s); goya_lang::verify_scoped_unit(i, u, b);"
        code, output = self.run_gate({"consumer": self.gssh7_rows(verified)})
        self.assertEqual(code, 0, output)
        self.assertIn("3 Rust roots covered", output)

        # A compiler that never checks the digest cannot claim to compile units.
        code, output = self.run_gate({"consumer": self.gssh7_rows("admit_v7(s);")})
        self.assertEqual(code, 1)
        self.assertIn("must verify units by sha256", output)

        rows = self.gssh7_rows(verified)
        undeclared = [rows[0], {k: v for k, v in rows[1].items() if k != "logic_sets"}, rows[2]]
        cases = (
            (undeclared, "declares no logic_sets"),
            ([rows[0], rows[1], {**rows[2], "bridge": "example"}], "name a bridge row"),
            ([rows[0], rows[1], {**rows[2], "bridge": None}], "name a bridge row"),
            ([rows[0], {**rows[1], "bridge": "runtime"}, rows[2]], "only dispatch rows name a bridge"),
            ([rows[0], {**rows[1], "logic_sets": "both"}, rows[2]], "invalid logic_sets"),
            ([rows[0], {**rows[1], "profile": "GSSH/4"}, rows[2]], "names GSSH/7"),
            ([{**rows[0], "profile": "GSSH/7", "logic_sets": "pure_only"}, rows[1], rows[2]],
             "no GSSH/7 admission or selection"),
        )
        for consumers, message in cases:
            consumers = [{k: v for k, v in row.items() if v is not None} for row in consumers]
            with self.subTest(message=message):
                code, output = self.run_gate({"consumer": consumers})
                self.assertEqual(code, 1, output)
                self.assertIn(message, output)

    def test_unregistered_selection_root_fails(self) -> None:
        rows = self.gssh7_rows("admit_v7(s); logic_set::verify_unit(i, u, b);")
        code, output = self.run_gate({"consumer": rows[:2]})
        self.assertEqual(code, 1)
        self.assertIn("admission without a register row: crates/runtime", output)

    def test_unregistered_admission_root_fails(self) -> None:
        other = {**self.row, "source_root": "crates/another"}
        code, output = self.run_gate({"consumer": [other]})
        self.assertEqual(code, 1)
        self.assertIn("admission without a register row: crates/example", output)

    def test_absent_external_source_escape_is_rejected(self) -> None:
        external = {**self.row, "source_root": "../outside", "status": "blocked",
                    "external_checkout": True, "evidence": ["external/absent.rs"]}
        code, output = self.run_gate({"consumer": [self.row, external]})
        self.assertEqual(code, 1)
        self.assertIn("source root escapes repository", output)

    def test_evidence_escape_and_symlink_escape_are_rejected(self) -> None:
        (self.root / "escape").symlink_to(self.root.parent, target_is_directory=True)
        for evidence in ("../outside", "escape/outside"):
            code, output = self.run_gate({"consumer": [{**self.row, "evidence": [evidence]}]})
            self.assertEqual(code, 1)
            self.assertIn("evidence escapes repository", output)

    def test_partial_and_blocked_only_fail_when_complete_is_required(self) -> None:
        for status in ("partial", "blocked"):
            row = {**self.row, "status": status}
            code, output = self.run_gate({"consumer": [row]})
            self.assertEqual(code, 0, output)
            code, output = self.run_gate({"consumer": [row]}, "--require-complete")
            self.assertEqual(code, 1)
            self.assertIn("incomplete disposition", output)

    def test_absent_external_checkout_stays_blocked(self) -> None:
        row = {**self.row, "id": "external", "source_root": "external/crate",
               "status": "blocked", "external_checkout": True,
               "evidence": ["external/crate/lib.rs"]}
        code, output = self.run_gate({"consumer": [self.row, row]})
        self.assertEqual(code, 0, output)
        self.assertIn("External checkouts unavailable and left blocked: external", output)
        code, output = self.run_gate({"consumer": [self.row, row]}, "--require-complete")
        self.assertEqual(code, 1)
        self.assertIn("incomplete disposition", output)


if __name__ == "__main__":
    unittest.main()
