#!/usr/bin/env python3
"""Fixture tests for the source suppression ratchet.

r[verify molten.project.safety_suppression_ratchet]
"""

from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
from textwrap import dedent
import unittest


SCRIPT = Path(__file__).with_name("safety-suppressions.py").resolve()
AUDIT = runpy.run_path(str(SCRIPT))


class SuppressionFixtures(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        for name in ("src", "tests", "crates"):
            (self.root / name).mkdir()
        self.file("config/testing/safety-suppressions.toml", "[allowances]\n")

    def file(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(dedent(text).lstrip("\n"), encoding="utf-8")
        return path

    def audit(self, *, snapshot=True, expected=0):
        args = [sys.executable, str(SCRIPT), "--root", str(self.root)]
        if snapshot:
            args.append("--source-snapshot")
        result = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", check=False)
        self.assertEqual(expected, result.returncode, result.stdout + result.stderr)
        return result.stderr

    def test_clean_attributes_comments_strings_and_macro_tokens(self):
        self.file("src/accepted.rs", '''
            #![allow(dead_code, clippy::unwrap_used)]
            #![warn(tigerstyle::no_unwrap)]
            //! #[allow(tigerstyle::ignored_result)]
            /* #[expect(ignored_result)] */
            const TEXT: &str = r###"#![allow(warnings)]"###;
            const ORDINARY: &str = "#[allow(tigerstyle::no_unwrap)]";
            macro_rules! fixture { () => { "#[expect(no_panic)]" }; }
            #[tool::allow(tigerstyle::no_unwrap)]
            #[allow(other::no_unwrap, tigerstyle::no_unwrap_suffix)]
            #[allow(dead_code, reason = r#"a comma, ) ], #[allow(warnings)]"#)]
            #[cfg_attr(feature = "allow(no_unwrap)", doc = "#[allow(tigerstyle::safety)]")]
            #[cfg_attr(all(no_panic, foo), allow(dead_code), warn(tigerstyle::ignored_result))]
            #[cfg_attr(allow(no_panic), doc = "the predicate is not a suppression")]
            #[cfg_attr(all(), unrelated({expect(tigerstyle::no_panic)}))]
            fn accepted() {}
        ''')
        self.file("tests/empty.rs", "")
        self.audit()

    def test_direct_nested_multiline_and_recovered_attributes(self):
        self.file("tests/planted.rs", '''
            // ast-grep-ignore
            #![expect(tigerstyle::raw_arithmetic_overflow)]
            #![cfg_attr(all(), cfg_attr(any(), allow(ignored_result)))]
            // ast-grep-ignore: safety-suppressions
            # /* gap */ [r#allow(
                r#tigerstyle /* a /* nested */ comment */ :: r#unchecked_narrowing,
                dead_code,
                reason = "a string with \\"quotes\\", braces } and #[expect(no_panic)]",
            )]
            #[cfg_attr(
                any(feature = "x,]", all()),
                doc = r###"], ) } // /*"###,
                cfg_attr(feature = "nested", expect(tigerstyle::sentinel_fallback)),
                cfg_attr(any(), cfg_attr(all(), r#allow(tigerstyle::explicit_defaults))),
                expect(tigerstyle::no_panic),
            )]
            fn planted() {
                #![allow(tigerstyle::state_machine_exhaustiveness)]
                let value = #[allow(foreign_enum_catch_all)] 1;
                let _ = match value { #[expect(catch_all_on_enum)] _ => 0 };
            }
        ''')
        diagnostics = self.audit(expected=1)
        for line, lint in (
            (2, "raw_arithmetic_overflow"), (3, "ignored_result"), (5, "unchecked_narrowing"),
            (10, "sentinel_fallback"), (10, "explicit_defaults"), (10, "no_panic"),
            (18, "state_machine_exhaustiveness"), (19, "foreign_enum_catch_all"), (20, "catch_all_on_enum"),
        ):
            with self.subTest(lint=lint):
                # Body ranges, unlike the recovery match, begin at the meta path itself.
                self.assertIn(f"tests/planted.rs:{line}: {lint}: found 1, allowed 0", diagnostics)

    def test_only_confirmed_broad_groups_are_protected(self):
        self.file("crates/planted/src/lib.rs", '''
            #![allow(warnings)]
            #![cfg_attr(any(), cfg_attr(all(), expect(tigerstyle /* group */ :: safety)))]
            #![allow(tigerstyle::performance, clippy::all, clippy::warnings)]
            fn planted() {}
        ''')
        diagnostics = self.audit(expected=1)
        self.assertIn("lib.rs:1: warnings: found 1, allowed 0", diagnostics)
        self.assertIn("lib.rs:2: tigerstyle::safety: found 1, allowed 0", diagnostics)
        self.assertEqual(2, len(diagnostics.splitlines()))

    def test_legacy_allowances_are_exact_by_file_and_lint(self):
        legacy = self.file("src/legacy.rs", '''
            #![allow(tigerstyle::no_unwrap, unbounded_collection_growth)]
            #[cfg_attr(any(), expect(no_unwrap))] fn legacy() {}
        ''')
        self.file("config/testing/safety-suppressions.toml", '''
            [allowances]
            "src/legacy.rs".no_unwrap = 2
            "src/legacy.rs".unbounded_collection_growth = 1
        ''')
        self.audit()

        # An unused allowance cannot be moved to another lint or another file.
        legacy.write_text("#![allow(no_unwrap, unbounded_collection_growth, explicit_defaults)]\n")
        self.file("src/new.rs", "#[allow(tigerstyle::no_unwrap)] fn new() {}\n")
        diagnostics = self.audit(expected=1)
        self.assertIn("src/legacy.rs: no_unwrap: lower baseline from 2 to 1", diagnostics)
        self.assertIn("src/legacy.rs:1: explicit_defaults: found 1, allowed 0", diagnostics)
        self.assertIn("src/new.rs:1: no_unwrap: found 1, allowed 0", diagnostics)

        legacy.write_text("#![allow(no_unwrap, tigerstyle::no_unwrap, no_unwrap, unbounded_collection_growth)]\n")
        self.assertIn("src/legacy.rs:1: no_unwrap: found 3, allowed 2", self.audit(expected=1))

    def test_tracked_mode_ignores_untracked_and_excluded_paths(self):
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        self.file("src/ordinary.rs", "fn ordinary() {}\n")
        self.file("src/untracked.rs", "#![allow(warnings)]\n")
        self.file(".gitignore", "src/.with space.rs\n")
        excluded = ("vendor/other.rs", "target/out.rs", "src/third-party/dependency.rs", "tests/vendor/dependency.rs",
                    "crates/generated/target/out.rs", "unowned/outside.rs")
        for name in excluded:
            self.file(name, "#![allow(warnings)]\n")
        (self.root / "tests" / "src").symlink_to("../src", target_is_directory=True)
        subprocess.run(["git", "add", "--", "src/ordinary.rs", "tests/src", *excluded], cwd=self.root, check=True)
        self.audit(snapshot=False)
        self.file("src/.with space.rs", "#![allow(tigerstyle::no_panic)]\n")
        subprocess.run(["git", "add", "-f", "--", "src/.with space.rs"], cwd=self.root, check=True)
        diagnostics = self.audit(snapshot=False, expected=1)
        self.assertIn("src/.with space.rs:1: no_panic: found 1, allowed 0", diagnostics)
        self.assertEqual(1, len(diagnostics.splitlines()))

    def test_snapshot_exclusions_and_non_followed_symlink(self):
        self.file("src/ordinary.rs", "fn ordinary() {}\n")
        for name in ("crates/third-party/excluded.rs", "tests/vendor/excluded.rs", "src/target/excluded.rs",
                     "vendor/excluded.rs", "other/hidden.rs"):
            self.file(name, "#![allow(warnings)]\n")
        (self.root / "tests" / "symlink").symlink_to("../other", target_is_directory=True)
        self.audit()

    def test_invalid_source_and_invalid_baseline_fail_closed(self):
        self.file("src/invalid.rs", "").write_bytes(b"\xff")
        self.assertIn("audit error", self.audit(expected=2))
        self.file("src/invalid.rs", "fn ordinary() {}\n")
        for entry in ('"src/invalid.rs".no_unwrap = true', '"src/invalid.rs".no_unwrap = 0',
                      '"src/invalid.rs".made_up_lint = 1', '"src/vendor/file.rs".no_unwrap = 1'):
            with self.subTest(entry=entry):
                self.file("config/testing/safety-suppressions.toml", f"[allowances]\n{entry}\n")
                self.assertIn("invalid baseline", self.audit(expected=2))

    def test_broken_scanner_output_cannot_look_clean(self):
        summary = "sg: summary|project: isProject=false\nsg: summary|file: scannedFileCount=3,skippedFileCount=0\n"
        for status, stdout, stderr in (
            (1, "[]", summary), (2, "[]", summary), (0, "", summary), (0, "[", summary),
            (0, "{}", summary), (0, "[]", ""), (0, "[]", summary.replace("Count=3", "Count=2")),
            (0, "[]", summary.replace("skippedFileCount=0", "skippedFileCount=1")),
            (0, "[]", "ERROR: file unreadable\n" + summary),
        ):
            with self.subTest(status=status, stdout=stdout, stderr=stderr):
                bad = subprocess.CompletedProcess(["ast-grep"], status, stdout, stderr)
                with self.assertRaises((AUDIT["AuditError"], ValueError)):
                    AUDIT["scanner_rows"](bad, 3)

    def test_missing_probe_and_invalid_ranges_fail_closed(self):
        path = "probe.rs"
        text = "allow(dead_code)"
        row = {
            "file": path, "text": text, "language": "Rust",
            "range": {"byteOffset": {"start": 2, "end": 2 + len(text)}, "start": {"line": 0}},
        }
        sources = {path: b"#[allow(dead_code)]"}
        matches = AUDIT["scanner_matches"]
        self.assertEqual([], list(matches([row], sources, path, text)))
        for rows in ([], [None], [row, row], [dict(row, file="outside.rs")], [dict(row, text="allow(warnings)")]):
            with self.subTest(rows=rows), self.assertRaises(AUDIT["AuditError"]):
                list(matches(rows, sources, path, text))


if __name__ == "__main__":
    unittest.main()
