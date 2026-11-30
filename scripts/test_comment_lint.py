from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from comment_lint import entries


SCRIPT = Path(__file__).with_name("comment_lint.py").resolve()


class CommentLintTests(unittest.TestCase):
    def test_only_comment_tokens_are_reported(self):
        examples = [
            ("mod.rs", 'const X:&str=r###" // /* "###; /* a /* b */ c */ // d',
             ["/* a /* b */ c */", "// d"]),
            ("example.py", 'print("# dato")  # real\n', ["# real"]),
            ("Cargo.toml", 'url = "a#b" # real', ["# real"]),
            ("schema.sql", "/* a /* b */ SELECT [item--id], '--'; -- real", ["/* a /* b */", "-- real"]),
            ("Makefile", 'word := yes# real\nall:\n\techo "# dato" # receta\n', ["# real", "# receta"]),
            ("run.sh", "#!/bin/bash\nfoo=#dato\ncat <<'END' # real\n# dato\nEND\n#\n", ["# real", "#"]),
            (".github/workflows/test.yml", """env:
  run: 'display # dato'
jobs:
  lint:
    defaults:
      run:
        shell: python
    steps:
    - run: |
        for i in range(2):
            print(i)
    - shell: bash
      run: 'echo ok  # uno'
    - shell: sh
      run: >
        echo ok  # dos
    - shell: bash
      run: |
        # tres
        echo '# dato'
""",
             ["# uno", "# dos", "# tres"]),
        ]
        for path, source, expected in examples:
            with self.subTest(path=path):
                self.assertCountEqual([entry.text for entry in entries(Path(path), source)], expected)

    def test_ratchet_checks_committed_and_untracked_changes_per_occurrence(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def git(*args):
                subprocess.run(["git", *args], cwd=root, capture_output=True, check=True)

            def lint():
                return subprocess.run([sys.executable, SCRIPT, "--base", "base"], cwd=root,
                                      capture_output=True, text=True)

            git("init", "-q")
            code = root / "main.rs"
            code.write_text("fn main() { /* uno */ /* dos */ }")
            git("add", ".")
            git("-c", "user.name=Test", "-c", "user.email=t@example.test", "commit", "-qm", "base")
            git("tag", "base")
            code.write_text("fn main() { /* uno */ }")
            self.assertEqual(lint().returncode, 0)
            code.write_text("fn main() { /* uno */ /* uno */ }")
            git("-c", "user.name=Test", "-c", "user.email=t@example.test", "commit", "-qam", "duplicado")
            (root / "new.rs").write_text("// nuevo")
            result = lint()
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertIn("main.rs:1:", result.stdout)
            self.assertIn("new.rs:1:", result.stdout)


class CommentExceptionTests(unittest.TestCase):
    def assert_ratchet(self, files, rejected=(), *, base=None):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def write(files):
                for name, source in files.items():
                    path = root / name
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text(source)

            def git(*args):
                subprocess.run(["git", *args], cwd=root, check=True, capture_output=True)

            git("init", "-q")
            write(base or {})
            git("add", ".")
            git("-c", "user.name=Test", "-c", "user.email=t@example.test",
                "commit", "--allow-empty", "-qm", "base")
            write(files)
            result = subprocess.run([sys.executable, SCRIPT, "--base", "HEAD"], cwd=root,
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, int(bool(rejected)), result.stdout + result.stderr)
            self.assertCountEqual(result.stdout.splitlines(),
                                  [f"{location}: comentario nuevo" for location in rejected])

    def test_safety_accepts_new_and_revised_proofs_before_unsafe(self):
        code = """fn read(p: &u8) -> u8 {
    // SAFETY: The borrow keeps the byte live
    // and aligned throughout the read.
    let value = unsafe { std::ptr::read(p) };
    value
}
// SAFETY: Callers must supply a live allocation.
pub unsafe fn access() {}
// SAFETY: The cell is immutable.
unsafe impl Sync for Cell {}
// SAFETY: The signature matches the linked library.
unsafe extern "C" { fn get() -> u8; }
// SAFETY: This symbol is unique in the binary.
#[unsafe(no_mangle)]
pub fn example() {}
"""
        original = """fn read(p: &u8) -> u8 {
    // SAFETY: The reference is valid.
    unsafe { std::ptr::read(p) }
}
"""
        self.assert_ratchet({"lib.rs": code}, base={"lib.rs": original})

    def test_safety_rejects_comments_without_an_adjacent_unsafe_keyword(self):
        code = """// SAFETY: No unsafe operation follows.
// A second line.
let name = r#"unsafe"#; /* unsafe */
// SAFETY: Raw identifier.
let r#unsafe = 1;
// SAFETY: An intervening call.
prepare();
unsafe { read() };
// SAFETY: Separated from the read.

unsafe { read() };
// SAFETY: End of file."""
        self.assert_ratchet({"lib.rs": code}, [f"lib.rs:{line}" for line in (1, 2, 3, 4, 6, 9, 12)])

    def test_action_pins_accept_new_actions_and_version_bumps(self):
        path = ".github/workflows/gate.yml"
        workflow = """jobs:
  gate:
    steps:
      - uses: example/checkout@%s # v1.2.3
      - name: Restore
        uses: example/cache/restore@%s # v4.5.6
""" % ("a" * 40, "b" * 40)
        old = workflow.split("      - name:")[0].replace("a" * 40, "c" * 40).replace("v1.2.3", "v1.2.2")
        self.assert_ratchet({path: workflow}, base={path: old})

    def test_action_pins_reject_other_lines_refs_versions_and_paths(self):
        path = ".github/workflows/gate.yml"
        action = "example/checkout@" + "a" * 40
        workflow = f"""jobs:
  gate:
    steps:
      - name: Checkout # v1.2.3
        uses: example/checkout@main # v1.2.3
      - uses: {action} # v1.2
      - uses: {action} # v1.2.3 extra
      - run: |
          uses: {action} # v1.2.3
"""
        files = {path: workflow}
        rejected = [f"{path}:{line}" for line in (4, 5, 6, 7, 9)]
        for other in (".github/workflows/gate.yaml", ".github/workflows/nested/gate.yml", "gate.yml"):
            files[other] = f"uses: {action} # v1.2.3"
            rejected.append(f"{other}:1")
        self.assert_ratchet(files, rejected)

    def test_plugin_api_accepts_inner_and_outer_line_rustdoc(self):
        source = "//! Stable wire format.\n/// Timeout in milliseconds.\npub struct Timeout(u64);"
        self.assert_ratchet({"plugins/sdk/src/time.rs": source,
                             "crates/rad-plugin-contract/src/wire/time.rs": source})

    def test_plugin_api_rejects_ordinary_comments_and_rustdoc_outside_its_sources(self):
        files = {}
        rejected = []
        for path in ("plugins/media/src/lib.rs", "plugins/sdk/tests/api.rs",
                     "crates/rad-plugin-contract/src_extra/lib.rs"):
            files[path] = "//! Module.\n/// Timeout.\npub struct Timeout(u64);"
            rejected.extend([f"{path}:1", f"{path}:2"])
        for path in ("plugins/sdk/src/lib.rs", "crates/rad-plugin-contract/src/lib.rs"):
            files[path] = "// Ordinary.\n//// Separator.\n/** Block doc. */\n/*\n/// Inside block.\n*/"
            rejected.extend(f"{path}:{line}" for line in range(1, 7))
        self.assert_ratchet(files, rejected)
