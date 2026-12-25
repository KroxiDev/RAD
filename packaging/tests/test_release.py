"""Contratos críticos del artefacto distribuible, con paquetes sintéticos."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import shutil
import tarfile
import tempfile
import unittest
from unittest import mock
import importlib.util

ROOT = Path(__file__).resolve().parents[2]
SOURCE = json.loads((ROOT / "packaging/release.json").read_text())
VERSION = f"{SOURCE['version']}-{SOURCE['pkgrel']}"
FILENAME = f"{SOURCE['package']}-{VERSION}-x86_64.pkg.tar.zst"
DEBUG_FILENAME = f"{SOURCE['package']}-debug-{VERSION}-x86_64.pkg.tar.zst"
BINARIES = ("rad-editor", "rad-runtime", "rad-launcher-helper", "rad-tray", "rad-cli",
            "rad-update-coordinator", "rad-update-installer")

SPEC = importlib.util.spec_from_file_location("rad_release", ROOT / "packaging/release.py")
TOOL = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(TOOL)


def synthetic_package(directory, version=None, startdir=None):
    path = Path(directory) / FILENAME
    info = (f"pkgname = rust-action-deck\npkgver = {version or SOURCE['version'] + '-' + str(SOURCE['pkgrel'])}\narch = x86_64\n").encode()
    with tarfile.open(path, "w") as archive:
        member = tarfile.TarInfo(".PKGINFO")
        member.size = len(info)
        archive.addfile(member, io.BytesIO(info))
        if startdir is not None:
            buildinfo = f"format = 2\nstartdir = {startdir}\nbuilddir = /tmp/rad-package-fixture\n".encode()
            entry = tarfile.TarInfo(".BUILDINFO")
            entry.size = len(buildinfo)
            archive.addfile(entry, io.BytesIO(buildinfo))
    return path


def compile_binaries(directory):
    directory.mkdir(parents=True)
    for number, name in enumerate(BINARIES):
        subprocess.run(["cc", "-x", "c", "-g0", "-Wl,--build-id", "-o", directory / name, "-"],
                       input=f"int main(void) {{ return {number}; }}\n", text=True, check=True)


def write_package_info(root, name, version, startdir):
    (root / ".PKGINFO").write_text(f"pkgname = {name}\npkgver = {version}\narch = x86_64\n")
    (root / ".BUILDINFO").write_text(f"format = 2\nstartdir = {startdir}\nbuilddir = /tmp/rad-package-fixture\n")
    (root / ".MTREE").touch()


def archive_package(package, tree):
    subprocess.run(["bsdtar", "--zstd", "-cf", package, "-C", tree, ".PKGINFO", ".BUILDINFO",
                    ".MTREE", "usr"], check=True)


def package_checksums(*packages):
    return "".join(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n" for path in packages)


def split_packages(dist, main, debug, defect=None):
    startdir = "/tmp/rad-recipe-fixture"
    write_package_info(main, SOURCE["package"], VERSION, startdir)
    debug.mkdir()
    write_package_info(debug, SOURCE["package"] + "-debug",
                       "9.9.9-7" if defect == "wrong version" else VERSION,
                       "/home/synthetic/checkout" if defect == "personal build path" else startdir)
    binaries = main / "usr/lib/rad"
    symbols = debug / "usr/lib/debug/usr/lib/rad"
    symbols.mkdir(parents=True)
    if defect == "repeated build ID":
        shutil.copyfile(binaries / BINARIES[0], binaries / BINARIES[1])
    for name in BINARIES:
        binary = binaries / name
        symbol = symbols / (name + ".debug")
        subprocess.run(["objcopy", "--only-keep-debug", binary, symbol], check=True)
        if defect != "unstripped" or name != BINARIES[0]:
            subprocess.run(["strip", "--strip-unneeded", binary], check=True)
        notes = subprocess.run(["readelf", "-n", binary], env={**os.environ, "LC_ALL": "C"},
                               text=True, capture_output=True, check=True).stdout
        build_id = re.search(r"Build ID: ([a-f0-9]+)", notes)[1]
        link = debug / "usr/lib/debug/.build-id" / build_id[:2] / (build_id[2:] + ".debug")
        link.parent.mkdir(parents=True, exist_ok=True)
        if not link.is_symlink():
            target = symbol
            if defect == "wrong link" and name == BINARIES[0]:
                target = symbols / (BINARIES[1] + ".debug")
            link.symlink_to(os.path.relpath(target, link.parent))
            link.with_suffix("").symlink_to(os.path.relpath(debug / "usr/lib/rad" / name, link.parent))
    first, second = [symbols / (name + ".debug") for name in BINARIES[:2]]
    if defect == "missing build ID":
        subprocess.run(["objcopy", "--remove-section", ".note.gnu.build-id", binaries / BINARIES[0]], check=True)
    if defect == "swapped symbols":
        first_bytes = first.read_bytes()
        first.write_bytes(second.read_bytes())
        second.write_bytes(first_bytes)
    if defect in (".debug_info", ".zdebug_info"):
        subprocess.run(["objcopy", "--add-section", f"{defect}={main / '.PKGINFO'}", first], check=True)
    sources = debug / "usr/src/debug" / SOURCE["package"]
    sources.mkdir(parents=True)
    if defect == "extra file":
        (sources / "fixture.c").write_text("int fixture;")
    for name in BINARIES:
        subprocess.run(["objcopy", f"--add-gnu-debuglink={symbols / (name + '.debug')}", binaries / name], check=True)
    if defect == "bad CRC":
        with first.open("ab") as output:
            output.write(b"changed")
    archive_package(dist / FILENAME, main)
    if defect != "missing debug":
        archive_package(dist / DEBUG_FILENAME, debug)


class ReleaseContract(unittest.TestCase):
    def test_arch_package_shares_identical_license_files(self):
        with tempfile.TemporaryDirectory() as directory:
            srcdir = Path(directory) / "src"
            pkgdir = Path(directory) / "pkg"
            licenses = Path("usr/share/licenses") / SOURCE["package"]
            first = licenses / "first/LICENSE"
            second = licenses / "second/COPYING"
            distinct = licenses / "third/LICENSE"
            outside = Path("usr/share/doc/sample")
            bundle = srcdir / "rad"
            for relative in (first, second, distinct, outside):
                (bundle / relative).parent.mkdir(parents=True, exist_ok=True)
            (bundle / first).write_bytes(b"same notice")
            shutil.copy2(bundle / first, bundle / second)
            shutil.copy2(bundle / first, bundle / outside)
            (bundle / distinct).write_bytes(b"other terms")
            pkgdir.mkdir()
            recipe = (ROOT / "packaging/arch/PKGBUILD.in").read_text()
            subprocess.run(["bash", "-e"], input=recipe.replace("@PACKAGE@", SOURCE["package"]) + "\npackage\n",
                           text=True, env={**os.environ, "srcdir": str(srcdir), "pkgdir": str(pkgdir)}, check=True)
            self.assertTrue((pkgdir / first).samefile(pkgdir / second))
            self.assertEqual((pkgdir / second).read_bytes(), b"same notice")
            self.assertEqual((pkgdir / distinct).read_bytes(), b"other terms")
            self.assertFalse((pkgdir / first).samefile(pkgdir / outside))

    def package(self, directory, version=None, startdir=None):
        return synthetic_package(directory, version, startdir)

    def run_metadata(self, path):
        return subprocess.run([
            "python3", str(ROOT / "packaging/release.py"), "metadata",
            "--package", str(path), "--commit", "1" * 40,
        ], text=True, capture_output=True)

    def test_metadata_binds_exact_package_bytes_and_arch_revision(self):
        with tempfile.TemporaryDirectory() as directory:
            package = self.package(directory)
            result = self.run_metadata(package)
            self.assertEqual(result.returncode, 0, result.stderr)
            metadata = json.loads(result.stdout)
            self.assertEqual(metadata, {
                **SOURCE, "file": FILENAME, "size": package.stat().st_size,
                "sha256": hashlib.sha256(package.read_bytes()).hexdigest(),
                "commit": "1" * 40,
            })

    def test_rejects_package_with_another_version_despite_expected_filename(self):
        with tempfile.TemporaryDirectory() as directory:
            package = self.package(directory, "9.9.9-7")
            result = self.run_metadata(package)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, "")

    def test_stage_contains_only_production_siblings_and_stable_desktop_units(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            binaries = base / "bin"
            binaries.mkdir()
            names = set(BINARIES)
            for name in names | {"plugin-integration-fixture", "rad-launcher-fixture"}:
                (binaries / name).write_bytes(Path("/usr/bin/true").read_bytes())
            stage = base / "stage"
            result = subprocess.run([
                "python3", str(ROOT / "packaging/release.py"), "stage",
                "--bin-dir", str(binaries), "--output", str(stage),
            ], capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual({p.name for p in (stage / "usr/lib/rad").iterdir()}, names)
            entry = (stage / "usr/share/applications/io.github.KroxiDev.RAD.desktop").read_text()
            self.assertIn("Exec=/usr/lib/rad/rad-editor\n", entry)
            unit = (stage / "usr/lib/systemd/user/rad-runtime.service").read_text()
            self.assertIn("ExecStart=/usr/lib/rad/rad-runtime\n", unit)
            self.assertNotIn("target/release", unit + entry)
            self.assertTrue((stage / "usr/bin/rad-editor").is_symlink())
            self.assertTrue((stage / "usr/share/licenses/rust-action-deck/LICENSE").is_file())
            self.assertEqual(
                (stage / "usr/share/licenses/rust-action-deck/third-party/phosphor/LICENSE").read_bytes(),
                (ROOT / "crates/rad-editor/assets/phosphor/LICENSE").read_bytes())
            self.assertFalse(any(p.name in {".env", "store.db", "editor.json", "examples"}
                                 for p in stage.rglob("*")))

    def test_production_build_refuses_a_dirty_tree_before_invoking_cargo(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)
            (repo / "packaging").mkdir()
            for name in ("release.py", "release.json"):
                shutil.copyfile(ROOT / "packaging" / name, repo / "packaging" / name)
            subprocess.run(["git", "init", "--quiet", str(repo)], check=True)
            result = subprocess.run([
                "python3", str(repo / "packaging/release.py"), "build", "--plan",
            ], text=True, capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("dirty", result.stderr.lower())
            self.assertNotIn("cargo build", result.stdout)

    def plan_for_host(self, os_release):
        read_text = Path.read_text

        def fixture_read(path, *args, **kwargs):
            if path == Path("/etc/os-release"):
                return os_release
            return read_text(path, *args, **kwargs)

        def fixture_git(*args):
            return {"status": "", "rev-parse": "1" * 40, "show": "1"}[args[0]]

        output = io.StringIO()
        with (mock.patch.object(Path, "read_text", fixture_read),
              mock.patch.object(TOOL, "git", fixture_git),
              mock.patch.object(TOOL.os, "geteuid", return_value=1000),
              mock.patch.object(TOOL.platform, "machine", return_value="x86_64"),
              contextlib.redirect_stdout(output)):
            TOOL.build(plan=True)
        return output.getvalue()

    def test_build_identifies_supported_hosts_without_changing_update_compatibility(self):
        for version in ("4.0.6", "4.6.3", "4.10.0"):
            with self.subTest(version=version):
                output = self.plan_for_host(f'ID="omarchy"\nVERSION_ID="{version}"\n')
                self.assertIn(f"build_base=omarchy-{version}", output)
                self.assertIn("cargo build --offline --locked", output)
        self.assertEqual(SOURCE["base"], "omarchy-4.0.6")
        self.assertEqual(SOURCE["schema"], 1)

    def test_build_rejects_unapproved_hosts(self):
        for host in ('ID=arch\nVERSION_ID=4.5.0\n',
                     'ID=omarchy\nVERSION_ID=4.0.5\n',
                     'ID=omarchy\n'):
            with self.subTest(host=host), self.assertRaisesRegex(ValueError, "build base"):
                self.plan_for_host(host)

    def build_fixture(self, repo, development=False, defect=None):
        shutil.copytree(ROOT / "packaging", repo / "packaging")
        for relative in ("LICENSE", "README.md", "README.es.md",
                         "crates/rad-editor/assets/phosphor/LICENSE",
                         "crates/rad-editor/assets/phosphor/SOURCE.json"):
            destination = repo / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, destination)
        (repo / ".gitignore").write_text("target/\n")
        git_env = {**os.environ, "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1",
                   "GIT_AUTHOR_NAME": "Synthetic", "GIT_AUTHOR_EMAIL": "synthetic@example.invalid",
                   "GIT_COMMITTER_NAME": "Synthetic", "GIT_COMMITTER_EMAIL": "synthetic@example.invalid"}
        for args in (("init", "--quiet"), ("add", "."), ("commit", "--quiet", "-m", "fixture")):
            subprocess.run(["git", *args], cwd=repo, env=git_env, check=True)

        read_text, run = Path.read_text, subprocess.run

        def fixture_read(path, *args, **kwargs):
            if path == Path("/etc/os-release"):
                return 'ID="omarchy"\nVERSION_ID="4.5.0"\n'
            return read_text(path, *args, **kwargs)

        def external_tools(args, **kwargs):
            command = Path(args[0]).name
            if command == "cargo" and args[1] == "build":
                binaries = Path(kwargs["env"]["CARGO_TARGET_DIR"]) / "x86_64-unknown-linux-gnu/release"
                compile_binaries(binaries)
                output = ""
            elif command == "cargo" and args[1] == "metadata":
                output = '{"packages": []}'
            elif command == "rustc":
                manifest = json.loads((repo / "packaging/notices/manifest.json").read_text())
                output = f"commit-hash: {manifest['groups']['rust-std']['revision']}\n"
            elif command == "pacman":
                output = "glibc 2.42-1\n"
            elif command == "makepkg":
                generated = Path(args[args.index("--config") + 1]).read_text()
                system_config = "source /etc/makepkg.conf\n"
                self.assertEqual(generated.splitlines(keepends=True).count(system_config), 1)
                config = Path(kwargs["cwd"]) / "makepkg-synthetic-base.conf"
                config.write_text(generated.replace(
                    system_config, 'COMPRESSZST=(zstd -c -T0 -)\nSTRIP_SHARED="-S"\n'))
                check = 'source "$1"; source "$2"; printf "%s\\n" "${COMPRESSZST[@]}" "$STRIP_SHARED" "${options[@]}"'
                values = run(["bash", "-c", check, "bash", config, Path(kwargs["cwd"]) / "PKGBUILD"],
                             capture_output=True, text=True, check=True)
                self.assertEqual(values.stdout.splitlines(),
                                 ["zstd", "-c", "-T1", "-19", "--long=26", "-", "--strip-unneeded", "strip", "debug"])
                dist = Path(kwargs["env"]["PKGDEST"])
                bundle = Path(kwargs["cwd"]) / f"rad-{SOURCE['version']}-{SOURCE['pkgrel']}.tar.zst"
                with tempfile.TemporaryDirectory() as extracted:
                    run(["/usr/bin/bsdtar", "-xf", str(bundle), "-C", extracted], check=True)
                    split_packages(dist, Path(extracted) / "rad", Path(extracted) / "debug", defect)
                output = ""
            else:
                return run(args, **kwargs)
            return subprocess.CompletedProcess(args, 0, stdout=output, stderr="")

        with (mock.patch.object(TOOL, "ROOT", repo),
              mock.patch.object(Path, "read_text", fixture_read),
              mock.patch.object(TOOL.subprocess, "run", external_tools),
              mock.patch.object(TOOL.os, "geteuid", return_value=1000),
              mock.patch.object(TOOL.platform, "machine", return_value="x86_64"),
              mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": str(repo / "target"),
                                           "CARGO_HOME": str(repo / "target/cargo-home")}),
              contextlib.redirect_stdout(io.StringIO())):
            return TOOL.build(development=development)

    def test_build_verifies_package_pair_before_writing_metadata_or_development_marker(self):
        rejections = {
            "missing debug": "does not name the expected regular package",
            "unstripped": "mismatched symbols or unstripped executable",
            "missing build ID": "expected one ELF build ID",
            "repeated build ID": "duplicate ELF build ID",
            "swapped symbols": "mismatched symbols or unstripped executable",
            "bad CRC": "incorrect debuglink name or CRC",
            "wrong version": "identity does not match the release source",
            "personal build path": "build directories must be neutral",
            ".debug_info": "unexpected DWARF sections",
            ".zdebug_info": "unexpected DWARF sections",
            "extra file": r"unexpected entry .*/fixture\.c",
            "wrong link": "invalid build ID link",
        }
        for defect, reason in rejections.items():
            with self.subTest(defect=defect), tempfile.TemporaryDirectory() as directory:
                repo = Path(directory)
                with self.assertRaisesRegex(ValueError, reason):
                    self.build_fixture(repo, development=defect == "missing debug", defect=defect)
                dist, = (repo / "target/dist").iterdir()
                for marker in ("DEVELOPMENT-NOT-FOR-RELEASE", "rad-update.json", "SHA256SUMS"):
                    self.assertFalse((dist / marker).exists())

    def test_development_pair_has_its_marker_without_update_metadata(self):
        with tempfile.TemporaryDirectory() as directory:
            dist = self.build_fixture(Path(directory), development=True)
            for name in (FILENAME, DEBUG_FILENAME, "DEVELOPMENT-NOT-FOR-RELEASE"):
                self.assertTrue((dist / name).is_file())
            for name in ("rad-update.json", "SHA256SUMS"):
                self.assertFalse((dist / name).exists())

    def test_build_persists_real_host_and_compatible_identity_in_both_environment_files(self):
        with tempfile.TemporaryDirectory() as directory:
            dist = self.build_fixture(Path(directory))
            embedded = "usr/share/doc/rust-action-deck/build-environment.txt"
            recorded = (dist / "build-environment.txt").read_text()
            self.assertEqual((dist / "rad" / embedded).read_text(), recorded)
            embedded_info = subprocess.run(["bsdtar", "-xOf", dist / FILENAME, embedded],
                                           check=True, capture_output=True, text=True)
            self.assertEqual(embedded_info.stdout, recorded)
            fields = dict(line.split("=", 1) for line in recorded.splitlines() if "=" in line)
            self.assertEqual(fields.get("build_base"), "omarchy-4.5.0")
            self.assertEqual(fields["base"], "omarchy-4.0.6")
            self.assertEqual(fields["development"], "false")
            self.assertEqual(json.loads((dist / "rad-update.json").read_text())["base"], "omarchy-4.0.6")
            self.assertEqual((dist / "SHA256SUMS").read_text(),
                             package_checksums(dist / FILENAME, dist / DEBUG_FILENAME))

    def test_embedded_fonts_preserve_their_individual_notices(self):
        with tempfile.TemporaryDirectory() as directory:
            cache = Path(directory) / "fonts-crate"
            (cache / "fonts").mkdir(parents=True)
            (cache / "LICENSE-MIT").write_text("crate license")
            (cache / "fonts/UFL.txt").write_text("Ubuntu font license")
            (cache / "fonts/Hack-Regular.txt").write_text("Hack font notice")
            package = {"name": "epaint_default_fonts", "version": "0.36.2", "source": "registry",
                       "manifest_path": str(cache / "Cargo.toml"), "license_file": None}
            output = Path(directory) / "stage"
            TOOL.collect_licenses([package], output)
            notices = output / "usr/share/licenses/rust-action-deck/third-party/epaint_default_fonts-0.36.2"
            self.assertEqual((notices / "fonts/UFL.txt").read_text(), "Ubuntu font license")
            self.assertEqual((notices / "fonts/Hack-Regular.txt").read_text(), "Hack font notice")

    def test_missing_cache_notice_uses_only_exact_revision_pinned_upstream_text(self):
        with tempfile.TemporaryDirectory() as directory:
            cache = Path(directory) / "accesskit"
            cache.mkdir()
            (cache / ".cargo_vcs_info.json").write_text(json.dumps({"git": {
                "sha1": "a55d3e1a18bb9ef0e4bccc9083fb13c3e0ad8969"}}))
            package = {"name": "accesskit", "version": "0.24.1", "source": "registry",
                       "manifest_path": str(cache / "Cargo.toml"), "license_file": None}
            output = Path(directory) / "stage"
            TOOL.collect_licenses([package], output)
            notices = output / "usr/share/licenses/rust-action-deck/third-party/accesskit-0.24.1"
            self.assertEqual((notices / "LICENSE-MIT").read_bytes(),
                             (ROOT / "packaging/notices/accesskit/LICENSE-MIT").read_bytes())
            self.assertTrue((notices / "AUTHORS").is_file())
            (cache / ".cargo_vcs_info.json").write_text(json.dumps({"git": {"sha1": "0" * 40}}))
            with self.assertRaisesRegex(ValueError, "revision"):
                TOOL.collect_licenses([package], Path(directory) / "other-stage")

    def test_package_environment_cannot_restore_personal_paths_or_signing(self):
        hostile = {"PKGEXT": ".pkg.tar.review", "PACKAGER": "private synthetic name",
                   "BUILDDIR": "/synthetic/wrong", "GPGKEY": "synthetic-unused-key",
                   "CARCH": "aarch64", "PATH": "/usr/bin"}
        fixed = {"PKGEXT": ".pkg.tar.zst", "PACKAGER": "RAD release build",
                 "BUILDDIR": "/synthetic/build"}
        environment = TOOL.makepkg_environment(hostile, fixed)
        self.assertEqual(environment["PKGEXT"], ".pkg.tar.zst")
        self.assertEqual(environment["PACKAGER"], "RAD release build")
        self.assertEqual(environment["BUILDDIR"], "/synthetic/build")
        self.assertEqual(environment["CARCH"], "x86_64")
        self.assertNotIn("GPGKEY", environment)
        self.assertEqual(environment["PATH"], "/usr/bin")

    def test_metadata_rejects_personal_build_directories(self):
        with tempfile.TemporaryDirectory() as directory:
            package = self.package(directory, startdir="/home/synthetic/checkout")
            result = self.run_metadata(package)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("neutral", result.stderr.lower())
            self.assertEqual(result.stdout, "")


TAG = f"v{SOURCE['version']}-{SOURCE['pkgrel']}"
FAKE_GH = """#!/usr/bin/env python3
import json, os, sys
args = sys.argv[1:]
with open(os.environ["FAKE_GH_LOG"], "a") as log:
    log.write(json.dumps(args) + "\\n")
if args[:2] == ["release", "list"]:
    print(os.environ.get("FAKE_GH_RELEASES", "[]"))
elif args[:2] == ["release", "create"]:
    print("https://github.com/KroxiDev/RAD/releases/tag/" + args[2])
else:
    sys.exit(2)
"""


class PublishContract(unittest.TestCase):
    """A release is created only from a verified production build of the current main."""

    def setUp(self):
        self.base = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.base)
        bindir = self.base / "bin"
        bindir.mkdir()
        (bindir / "gh").write_text(FAKE_GH)
        (bindir / "gh").chmod(0o755)
        self.log = self.base / "gh.log"
        self.env = {**os.environ, "PATH": f"{bindir}:{os.environ['PATH']}",
                    "FAKE_GH_LOG": str(self.log), "GIT_CONFIG_GLOBAL": "/dev/null",
                    "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_NAME": "Synthetic",
                    "GIT_AUTHOR_EMAIL": "synthetic@example.invalid",
                    "GIT_COMMITTER_NAME": "Synthetic",
                    "GIT_COMMITTER_EMAIL": "synthetic@example.invalid"}
        self.origin = self.base / "origin.git"
        self.repo = self.base / "repo"
        self.git("init", "--quiet", "--bare", "--initial-branch=main", str(self.origin), cwd=self.base)
        self.git("init", "--quiet", "--initial-branch=main", str(self.repo), cwd=self.base)
        (self.repo / "packaging").mkdir()
        for name in ("release.py", "release.json"):
            shutil.copyfile(ROOT / "packaging" / name, self.repo / "packaging" / name)
        self.git("add", "packaging")
        self.git("commit", "--quiet", "-m", "source")
        self.git("remote", "add", "origin", str(self.origin))
        self.git("push", "--quiet", "origin", "main")
        self.commit = self.git("rev-parse", "HEAD")
        self.dist = self.base / "dist"
        self.dist.mkdir()
        main = self.base / "main-package"
        compile_binaries(main / "usr/lib/rad")
        split_packages(self.dist, main, self.base / "debug-package")
        self.package = self.dist / FILENAME
        self.debug = self.dist / DEBUG_FILENAME
        recorded = subprocess.run([
            "python3", str(self.repo / "packaging/release.py"), "metadata",
            "--package", str(self.package), "--commit", self.commit,
        ], text=True, capture_output=True, check=True).stdout
        (self.dist / "rad-update.json").write_text(recorded)
        (self.dist / "SHA256SUMS").write_text(package_checksums(self.package, self.debug))

    def git(self, *args, cwd=None):
        return subprocess.run(["git", *args], cwd=cwd or self.repo, env=self.env, check=True,
                              capture_output=True, text=True).stdout.strip()

    def publish(self, *extra, releases="[]"):
        return subprocess.run([
            "python3", str(self.repo / "packaging/release.py"), "publish", "--dist", str(self.dist), *extra,
        ], cwd=self.repo, env={**self.env, "FAKE_GH_RELEASES": releases}, text=True, capture_output=True)

    def created(self):
        calls = [json.loads(line) for line in self.log.read_text().splitlines()] if self.log.exists() else []
        return [call for call in calls if call[:2] == ["release", "create"]]

    def test_creates_a_draft_titled_by_version_with_empty_notes_and_the_four_assets(self):
        result = self.publish()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.created(), [[
            "release", "create", TAG, "--repo", "KroxiDev/RAD", "--target", self.commit,
            "--title", f"RAD {SOURCE['version']}-{SOURCE['pkgrel']}", "--notes", "", "--draft",
            str(self.package), str(self.debug), str(self.dist / "rad-update.json"), str(self.dist / "SHA256SUMS"),
        ]])

    def test_publish_flag_makes_it_visible_to_update_rad_at_once(self):
        result = self.publish("--publish")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(self.created()), 1)
        self.assertNotIn("--draft", self.created()[0])

    def test_refuses_a_build_that_is_no_longer_the_current_main(self):
        (self.repo / "later.txt").write_text("merged later\n")
        self.git("add", "later.txt")
        self.git("commit", "--quiet", "-m", "later")
        self.git("push", "--quiet", "origin", "main")
        result = self.publish()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("main", result.stderr)
        self.assertEqual(self.created(), [])

    def test_refuses_a_version_that_already_has_a_tag_or_a_draft(self):
        self.git("tag", TAG)
        self.git("push", "--quiet", "origin", TAG)
        tagged = self.publish()
        self.assertNotEqual(tagged.returncode, 0)
        self.assertIn("release.json", tagged.stderr)
        self.git("push", "--quiet", "--delete", "origin", TAG)
        drafted = self.publish(releases=json.dumps([{"tagName": TAG}]))
        self.assertNotEqual(drafted.returncode, 0)
        self.assertIn(TAG, drafted.stderr)
        self.assertEqual(self.created(), [])

    def test_refuses_development_or_altered_artifacts_before_contacting_github(self):
        sums = self.dist / "SHA256SUMS"
        package, debug = sums.read_text().splitlines(keepends=True)
        sums.write_text("0" * 64 + package[64:] + debug)
        altered = self.publish()
        self.assertNotEqual(altered.returncode, 0)
        self.assertIn("SHA256SUMS", altered.stderr)
        sums.unlink()
        (self.dist / "DEVELOPMENT-NOT-FOR-RELEASE").write_text("local only\n")
        development = self.publish()
        self.assertNotEqual(development.returncode, 0)
        self.assertIn("development", development.stderr.lower())
        self.assertFalse(self.log.exists(), "GitHub must not be contacted for an invalid artifact")

    def test_refuses_missing_altered_or_mismatched_symbols_before_contacting_github(self):
        self.debug.unlink()
        self.assertNotEqual(self.publish().returncode, 0)

        tree = self.base / "debug-package"
        (tree / ".MTREE").write_bytes(b"altered metadata")
        archive_package(self.debug, tree)
        self.assertNotEqual(self.publish().returncode, 0)

        symbols = tree / "usr/lib/debug/usr/lib/rad"
        shutil.copyfile(symbols / "rad-editor.debug", symbols / "rad-cli.debug")
        archive_package(self.debug, tree)
        (self.dist / "SHA256SUMS").write_text(package_checksums(self.package, self.debug))
        self.assertNotEqual(self.publish().returncode, 0)
        self.assertFalse(self.log.exists(), "GitHub must not be contacted for an invalid artifact")

    def test_refuses_missing_or_reordered_checksums_before_contacting_github(self):
        for packages in ((self.package,), (self.debug, self.package)):
            with self.subTest(order=[p.name for p in packages]):
                (self.dist / "SHA256SUMS").write_text(package_checksums(*packages))
                self.assertNotEqual(self.publish().returncode, 0)
                self.assertFalse(self.log.exists())


if __name__ == "__main__":
    unittest.main()
