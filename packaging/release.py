#!/usr/bin/env python3
"""Construcción, metadata y publicación de RAD. Construir nunca instala ni publica."""
import argparse
import contextlib
import hashlib
import json
from pathlib import Path
import re
import sys
import subprocess
import shutil
import struct
import os
import platform
import tempfile
import fcntl
import shlex
import tarfile
import zlib
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[1]
REPOSITORY = "KroxiDev/RAD"


def release_source():
    source = json.loads((ROOT / "packaging/release.json").read_text())
    if (source.get("schema") != 1 or source.get("product") != "RAD"
            or source.get("package") != "rust-action-deck"
            or source.get("architecture") != "x86_64"
            or not re.fullmatch(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", source.get("version", ""))
            or type(source.get("pkgrel")) is not int or source["pkgrel"] < 1
            or source.get("base") != "omarchy-4.0.6"):
        raise ValueError("invalid release source")
    return source


def filename(source, debug=False):
    name = source["package"] + ("-debug" if debug else "")
    return f"{name}-{source['version']}-{source['pkgrel']}-{source['architecture']}.pkg.tar.zst"


def validate_package_identity(package, source, debug=False):
    if package.name != filename(source, debug) or package.is_symlink() or not package.is_file():
        raise ValueError("package path does not name the expected regular package")
    size = package.stat().st_size
    if not 0 < size <= 536870912:
        raise ValueError("package size is outside the update contract")
    result = subprocess.run(["/usr/bin/bsdtar", "-xOf", str(package), ".PKGINFO"],
                            capture_output=True, timeout=15)
    if result.returncode:
        raise ValueError(f"cannot read package identity: {package.name}")
    info = result.stdout
    if len(info) > 65536:
        raise ValueError("package identity exceeds limit")
    fields = {}
    for line in info.decode("utf-8").splitlines():
        if " = " in line:
            key, value = line.split(" = ", 1)
            fields.setdefault(key, []).append(value)
    expected = {"pkgname": source["package"] + ("-debug" if debug else ""),
                "pkgver": f"{source['version']}-{source['pkgrel']}",
                "arch": source["architecture"]}
    if any(fields.get(key) != [value] for key, value in expected.items()):
        raise ValueError("package identity does not match the release source")
    buildinfo = subprocess.run(["/usr/bin/bsdtar", "-xOf", str(package), ".BUILDINFO"],
                               capture_output=True, timeout=15)
    if buildinfo.returncode == 0:
        if len(buildinfo.stdout) > 262144:
            raise ValueError("build information exceeds limit")
        for line in buildinfo.stdout.decode("utf-8").splitlines():
            if " = " not in line:
                continue
            key, value = line.split(" = ", 1)
            if key in ("builddir", "startdir") and not value.startswith(
                    ("/tmp/rad-package-", "/tmp/rad-recipe-", "/build/")):
                raise ValueError("package build directories must be neutral, without personal checkout paths")
    return size


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def metadata(package, commit):
    source = release_source()
    if not re.fullmatch(r"[a-f0-9]{40}", commit):
        raise ValueError("commit must be a full lowercase SHA-1 revision")
    size = validate_package_identity(package, source)
    return {**source, "file": package.name, "size": size, "sha256": sha256(package), "commit": commit}



BINARIES = ("rad-editor", "rad-runtime", "rad-launcher-helper", "rad-tray", "rad-cli",
            "rad-update-coordinator", "rad-update-installer")


@contextlib.contextmanager
def read_package_archive(package):
    with (subprocess.Popen(["zstd", "-dc", "--", package], stdout=subprocess.PIPE) as decoder,
          decoder.stdout as stream):
        try:
            with tarfile.open(fileobj=stream, mode="r|") as archive:
                yield archive
        except tarfile.TarError as error:
            raise ValueError(f"invalid package archive: {package.name}") from error
        while stream.read(65536):
            pass
        if decoder.wait():
            raise ValueError(f"cannot decompress package: {package.name}")


def copy_symbol_inputs(package, directory, *, debug):
    prefix = "usr/lib/debug/usr/lib/rad/" if debug else "usr/lib/rad/"
    names = [name + ".debug" if debug else name for name in BINARIES]
    expected = {prefix + name: directory / name for name in names}
    seen = set()
    links = {}
    with read_package_archive(package) as archive:
        for entry in archive:
            path = Path(entry.name)
            if (path.as_posix() != entry.name or path.is_absolute() or ".." in path.parts
                    or entry.name in seen):
                raise ValueError(f"ambiguous package entry: {entry.name}")
            seen.add(entry.name)
            if entry.name in expected or entry.name in (".BUILDINFO", ".PKGINFO", ".MTREE"):
                if not entry.isfile():
                    raise ValueError(f"expected regular file in {package.name}: {entry.name}")
                if entry.name in expected:
                    with expected[entry.name].open("xb") as output:
                        shutil.copyfileobj(archive.extractfile(entry), output)
            elif debug and entry.issym():
                links[entry.name] = entry.linkname
            elif entry.name.startswith(prefix) or (not entry.isdir() and
                    (debug or entry.name in ("usr", "usr/lib", "usr/lib/rad"))):
                raise ValueError(f"unexpected entry in {package.name}: {entry.name}")
    if not (expected.keys() | {".PKGINFO", ".BUILDINFO"}) <= seen:
        raise ValueError(f"missing entries in {package.name}")
    return links


class ElfSection(NamedTuple):
    kind: str
    offset: int
    size: int
    entry_size: int


def inspect_elf(path):
    result = subprocess.run(["readelf", "-WSn", path], env={**os.environ, "LC_ALL": "C"},
                            capture_output=True, text=True, errors="replace", timeout=15)
    ids = re.findall(r"\bBuild ID: ([0-9a-f]+)$", result.stdout, re.M)
    if result.returncode or len(ids) != 1:
        raise ValueError(f"expected one ELF build ID: {path.name}")
    sections = {}
    for name, kind, offset, size, entry_size in re.findall(
            r"^\s*\[\s*\d+\]\s+(\S+)\s+(\S+)\s+[0-9a-f]+\s+([0-9a-f]+)\s+([0-9a-f]+)\s+([0-9a-f]+)\b",
            result.stdout, re.M):
        sections[name] = ElfSection(kind, int(offset, 16), int(size, 16), int(entry_size, 16))
    return ids[0], sections


def verify_symbol_pair(binary, symbols):
    build_id, sections = inspect_elf(binary)
    debug_id, debug_sections = inspect_elf(symbols)
    if build_id != debug_id or ".symtab" in sections:
        raise ValueError(f"mismatched symbols or unstripped executable: {binary.name}")
    symtab = debug_sections.get(".symtab")
    if not symtab or symtab.kind != "SYMTAB" or not symtab.size > symtab.entry_size > 0:
        raise ValueError(f"missing or empty symbol table: {symbols.name}")
    if any(name.startswith((".debug_", ".zdebug_")) for name in debug_sections):
        raise ValueError(f"unexpected DWARF sections: {symbols.name}")
    name = symbols.name.encode() + b"\0"
    expected = name + bytes(-len(name) % 4) + struct.pack("<I", zlib.crc32(symbols.read_bytes()))
    link = sections.get(".gnu_debuglink")
    if not link or link.kind != "PROGBITS" or link.size != len(expected):
        raise ValueError(f"invalid .gnu_debuglink: {binary.name}")
    with binary.open("rb") as stream:
        stream.seek(link.offset)
        if stream.read(link.size) != expected:
            raise ValueError(f"incorrect debuglink name or CRC: {binary.name}")
    return build_id


def verify_symbols(package, debug_package, commit):
    document = metadata(package, commit)
    validate_package_identity(debug_package, document, debug=True)
    with tempfile.TemporaryDirectory() as work:
        directory = Path(work)
        copy_symbol_inputs(package, directory, debug=False)
        links = copy_symbol_inputs(debug_package, directory, debug=True)
        ids = set()
        for name in BINARIES:
            build_id = verify_symbol_pair(directory / name, directory / (name + ".debug"))
            if build_id in ids:
                raise ValueError(f"duplicate ELF build ID: {name}")
            ids.add(build_id)
            link = f"usr/lib/debug/.build-id/{build_id[:2]}/{build_id[2:]}"
            binary = "usr/lib/rad/" + name
            debug_target = os.path.relpath("usr/lib/debug/" + binary + ".debug", Path(link).parent)
            binary_target = os.path.relpath(binary, Path(link).parent)
            if (links.pop(link + ".debug", None) != debug_target
                    or links.pop(link, binary_target) != binary_target):
                raise ValueError(f"invalid build ID link: {name}")
        if links:
            raise ValueError(f"unexpected debug package link: {next(iter(links))}")
    return document


def stage(binary_dir, output):
    """Assemble an allowlisted layout, never copy a build directory recursively."""
    if output.exists():
        raise ValueError("staging destination must not exist")
    for name in BINARIES:
        binary = binary_dir / name
        if binary.is_symlink() or not binary.is_file():
            raise ValueError(f"missing regular production binary: {name}")
        with binary.open("rb") as stream:
            header = stream.read(20)
        if (len(header) != 20 or header[:6] != b"\x7fELF\x02\x01"
                or struct.unpack("<H", header[18:20])[0] != 62):
            raise ValueError(f"not an x86-64 ELF: {name}")
    lib = output / "usr/lib/rad"
    lib.mkdir(parents=True)
    for name in BINARIES:
        shutil.copyfile(binary_dir / name, lib / name)
        (lib / name).chmod(0o755)
    links = output / "usr/bin"
    links.mkdir(parents=True)
    for name in ("rad-editor", "rad-cli"):
        (links / name).symlink_to(f"../lib/rad/{name}")
    files = {
        "usr/share/applications/io.github.KroxiDev.RAD.desktop":
            (ROOT / "packaging/io.github.KroxiDev.RAD.desktop").read_text().replace(
                "Exec=rad-editor\n", "Exec=/usr/lib/rad/rad-editor\n").encode(),
        "usr/share/pixmaps/io.github.KroxiDev.RAD.png": (ROOT / "packaging/rad.png").read_bytes(),
        "usr/share/licenses/rust-action-deck/LICENSE": (ROOT / "LICENSE").read_bytes(),
        "usr/share/licenses/rust-action-deck/third-party/phosphor/LICENSE":
            (ROOT / "crates/rad-editor/assets/phosphor/LICENSE").read_bytes(),
        "usr/share/licenses/rust-action-deck/third-party/phosphor/SOURCE.json":
            (ROOT / "crates/rad-editor/assets/phosphor/SOURCE.json").read_bytes(),
        "usr/share/rad/release.json": (ROOT / "packaging/release.json").read_bytes(),
        "usr/share/polkit-1/actions/io.github.KroxiDev.RAD.update.policy":
            (ROOT / "packaging/io.github.KroxiDev.RAD.update.policy").read_bytes(),
    }
    for name in ("rad-runtime", "rad-tray"):
        template = (ROOT / f"packaging/{name}.service").read_text()
        template = template.replace(f"ExecStart=/usr/local/bin/{name}", f"ExecStart=/usr/lib/rad/{name}")
        files[f"usr/lib/systemd/user/{name}.service"] = template.encode()
    for relative, contents in files.items():
        destination = output / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(contents)
        destination.chmod(0o644)



def run(*args, **kwargs):
    return subprocess.run(args, cwd=ROOT, check=True, **kwargs)


def git(*args):
    return run("git", *args, capture_output=True, text=True).stdout.strip()


def third_party_licenses(output, env):
    data = run("cargo", "metadata", "--offline", "--locked", "--format-version", "1",
               "--filter-platform", "x86_64-unknown-linux-gnu", env=env,
               capture_output=True, text=True).stdout
    collect_licenses(json.loads(data)["packages"], output)
    compiler = run("rustc", "--version", "--verbose", capture_output=True, text=True).stdout
    commit = re.search(r"^commit-hash: ([a-f0-9]{40})$", compiler, re.M)
    manifest = notice_manifest()
    if not commit or commit.group(1) != manifest["groups"]["rust-std"]["revision"]:
        raise ValueError("review pinned Rust standard-library notices for this compiler revision")
    copy_notice_group("rust-std", output / "usr/share/licenses/rust-action-deck/third-party/rust-std")



def notice_manifest():
    manifest = json.loads((ROOT / "packaging/notices/manifest.json").read_text())
    if manifest["schema"] != 1:
        raise ValueError("unsupported notice manifest")
    return manifest


def copy_notice_group(group, destination):
    provenance = notice_manifest()["groups"][group]
    destination.mkdir(parents=True, exist_ok=True)
    for name, digest in provenance["files"].items():
        source = ROOT / "packaging/notices" / group / name
        data = source.read_bytes()
        if source.is_symlink() or hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"upstream notice integrity mismatch: {group}/{name}")
        (destination / name).write_bytes(data)
        (destination / name).chmod(0o644)
    (destination / "SOURCE.json").write_text(json.dumps(provenance, indent=2) + "\n")


def collect_licenses(packages, output):
    destination = output / "usr/share/licenses/rust-action-deck/third-party"
    for package in packages:
        if package["source"] is None:
            continue
        source = Path(package["manifest_path"]).parent
        label = f"{package['name']}-{package['version']}"
        wanted = []
        for path in source.rglob("*"):
            if not path.is_file() or path.is_symlink():
                continue
            name = path.name.lower()
            if any(word in name for word in ("license", "licence", "copying", "notice", "copyright", "ofl.txt", "ufl.txt")):
                wanted.append(path)
        if package["name"] == "epaint_default_fonts":
            if package["version"] != "0.36.2":
                raise ValueError("review embedded font notices for this epaint_default_fonts version")
            for relative in ("fonts/UFL.txt", "fonts/Hack-Regular.txt"):
                notice = source / relative
                if not notice.is_file() or notice.is_symlink():
                    raise ValueError(f"missing embedded font notice {relative}")
                if notice not in wanted:
                    wanted.append(notice)
        explicit = package.get("license_file")
        if explicit:
            explicit = source / explicit
            if explicit.is_file() and explicit not in wanted:
                wanted.append(explicit)
        if not wanted:
            manifest = notice_manifest()
            group = manifest["crates"].get(f"{package['name']}@{package['version']}")
            if not group:
                raise ValueError(f"missing license texts in cached dependency {label}; review before distribution")
            vcs = json.loads((source / ".cargo_vcs_info.json").read_text())
            if vcs.get("git", {}).get("sha1") != manifest["groups"][group]["revision"]:
                raise ValueError(f"upstream notice revision mismatch: {label}")
            copy_notice_group(group, destination / label)
            continue
        for path in wanted:
            relative = path.relative_to(source)
            target = destination / label / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)
            target.chmod(0o644)


def glibc_min(binary_dir):
    versions = []
    for name in BINARIES:
        output = run("readelf", "--version-info", str(binary_dir / name),
                     text=True, capture_output=True).stdout
        versions.extend(tuple(map(int, version.split(".")))
                        for version in re.findall(r"GLIBC_([0-9]+(?:\.[0-9]+)+)", output))
    if not versions:
        raise ValueError("no glibc ABI version found")
    return ".".join(map(str, max(versions)))


def makepkg_environment(base, overrides):
    environment = base.copy()
    for name in ("PKGDEST", "SRCDEST", "SRCPKGDEST", "LOGDEST", "BUILDDIR", "PKGEXT",
                 "SRCEXT", "GPGKEY", "GNUPGHOME", "GPG_TTY", "PACKAGER", "CARCH"):
        environment.pop(name, None)
    environment.update(overrides)
    environment["CARCH"] = "x86_64"
    return environment


def build(development=False, plan=False, reuse_build=False):
    source = release_source()
    dirty = bool(git("status", "--porcelain", "--untracked-files=normal"))
    if dirty and not development:
        raise ValueError("dirty source tree: production releases require a clean identified revision; use --development only for local tests")
    if reuse_build and not development:
        raise ValueError("--reuse-build is allowed only for non-publishable development packages")
    if os.geteuid() == 0:
        raise ValueError("build packages as a normal user, not root")
    if platform.machine() != "x86_64":
        raise ValueError("the initial target is x86_64")
    os_release = dict(line.split("=", 1) for line in Path("/etc/os-release").read_text().splitlines()
                      if "=" in line)
    build_version = os_release.get("VERSION_ID", "").strip('"')
    if (os_release.get("ID", "").strip('"') != "omarchy"
            or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", build_version)
            or tuple(map(int, build_version.split("."))) < (4, 0, 6)):
        raise ValueError("the identified build base must be Omarchy 4.0.6 or later. This does not certify its rolling snapshot")
    build_base = f"omarchy-{build_version}"
    commit = git("rev-parse", "HEAD")
    epoch = git("show", "-s", "--format=%ct", "HEAD")
    tag = f"v{source['version']}-{source['pkgrel']}"
    if plan:
        print(f"{tag}: commit={commit}, development={development}, dirty={dirty}, build_base={build_base}")
        print("cargo build --offline --locked --release --workspace --bins --target x86_64-unknown-linux-gnu")
        print("assemble allowlisted layout, preserve dependency licenses, makepkg (no install, no publish)")
        return
    env = os.environ.copy()
    cargo_home = Path(env.get("CARGO_HOME", ROOT / "target/cargo-home")).absolute()
    target = Path(env.get("CARGO_TARGET_DIR", ROOT / "target")).absolute()
    env.update(CARGO_HOME=str(cargo_home), CARGO_TARGET_DIR=str(target),
               CARGO_BUILD_JOBS="2", CARGO_INCREMENTAL="0", SOURCE_DATE_EPOCH=epoch)
    env.pop("RUSTFLAGS", None)
    env.pop("CARGO_BUILD_TARGET", None)
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([
        f"--remap-path-prefix={ROOT}=/rad", f"--remap-path-prefix={cargo_home}=/cargo"])
    if not reuse_build:
        run("cargo", "build", "--offline", "--locked", "--release", "--workspace", "--bins",
            "--target", "x86_64-unknown-linux-gnu", env=env)
    destination = ROOT / "target/dist"
    destination.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix=f"{tag}-{'development-' if development else ''}{commit[:12]}-", dir=destination))
    binary_dir = target / "release" if reuse_build else target / "x86_64-unknown-linux-gnu/release"
    tree = directory / "rad"
    stage(binary_dir, tree)
    third_party_licenses(tree, env)
    snapshot = run("/usr/bin/pacman", "-Q", "glibc", "gcc-libs", "glib2", "libxkbcommon",
                   "wayland", "libglvnd", "systemd", "polkit", "pacman", "curl",
                   capture_output=True, text=True).stdout
    info = (f"base={source['base']}\nbuild_base={build_base}\ncommit={commit}\ndirty={str(dirty).lower()}\n"
            f"development={str(development).lower()}\n" + snapshot)
    docs = tree / "usr/share/doc/rust-action-deck"
    docs.mkdir(parents=True)
    (docs / "build-environment.txt").write_text(info)
    for name in ("README.md", "README.es.md"):
        shutil.copyfile(ROOT / name, docs / name)
    bundle = directory / f"rad-{source['version']}-{source['pkgrel']}.tar.zst"
    run("tar", "--sort=name", f"--mtime=@{epoch}", "--owner=0", "--group=0", "--numeric-owner",
        "-I", "zstd -T1 -19", "-cf", str(bundle), "-C", str(directory), "rad", env=env)
    bundle_digest = sha256(bundle)
    recipe = (ROOT / "packaging/arch/PKGBUILD.in").read_text()
    values = {"PACKAGE": source["package"], "VERSION": source["version"], "PKGREL": str(source["pkgrel"]),
              "GLIBC_MIN": glibc_min(tree / "usr/lib/rad"), "BUNDLE_SHA256": bundle_digest}
    for key, value in values.items():
        recipe = recipe.replace(f"@{key}@", value)
    if re.search(r"@[A-Z_]+@", recipe):
        raise ValueError("unresolved PKGBUILD field")
    (directory / "PKGBUILD").write_text(recipe)
    shutil.copyfile(ROOT / "packaging/arch/rad.install", directory / "rad.install")
    make_env = env.copy()
    make_env["PKGDEST"] = str(directory)
    with (tempfile.TemporaryDirectory(prefix="rad-package-") as package_build,
          tempfile.TemporaryDirectory(prefix="rad-recipe-") as recipe_directory):
        neutral = Path(recipe_directory)
        for path in (directory / "PKGBUILD", directory / "rad.install", bundle):
            shutil.copyfile(path, neutral / path.name)
        configuration = neutral / "makepkg.conf"
        overrides = {"PKGEXT": ".pkg.tar.zst", "PACKAGER": "RAD release build",
                     "BUILDDIR": package_build, "PKGDEST": str(directory),
                     "SRCDEST": str(directory / "sources"), "SRCPKGDEST": str(directory),
                     "LOGDEST": str(directory)}
        configuration.write_text("source /etc/makepkg.conf\n" + "".join(
            f"{key}={shlex.quote(value)}\n" for key, value in overrides.items())
            + 'COMPRESSZST=(zstd -c -T1 -19 --long=26 -)\nSTRIP_SHARED="--strip-unneeded"\n')
        subprocess.run(["/usr/bin/makepkg", "--config", str(configuration),
                        "--noconfirm", "--nosign", "--cleanbuild"], cwd=neutral,
                       env=makepkg_environment(make_env, overrides), check=True)
    package = directory / filename(source)
    debug_package = directory / filename(source, debug=True)
    document = verify_symbols(package, debug_package, commit)
    (directory / "build-environment.txt").write_text(info)
    if not development:
        if git("status", "--porcelain", "--untracked-files=normal") or git("rev-parse", "HEAD") != commit:
            raise ValueError("source changed during build; package is not a release artifact")
        (directory / "rad-update.json").write_text(json.dumps(document, indent=2) + "\n")
        (directory / "SHA256SUMS").write_text(package_checksums(document, debug_package))
    else:
        (directory / "DEVELOPMENT-NOT-FOR-RELEASE").write_text(
            "Local behavior check only. No update metadata is emitted. Do not upload as an official stable release.\n")
    print(directory)
    print("No installation or publication performed.")
    return directory


def package_checksums(document, debug_package):
    return f"{document['sha256']}  {document['file']}\n{sha256(debug_package)}  {debug_package.name}\n"


def release_assets(directory):
    """The verified files of a production build, still matching the metadata it recorded."""
    if (directory / "DEVELOPMENT-NOT-FOR-RELEASE").exists():
        raise ValueError("development builds are never published")
    source = release_source()
    package = directory / filename(source)
    debug_package = directory / filename(source, debug=True)
    recorded = json.loads((directory / "rad-update.json").read_text())
    if verify_symbols(package, debug_package, recorded.get("commit", "")) != recorded:
        raise ValueError("the package no longer matches its rad-update.json")
    sums = directory / "SHA256SUMS"
    if sums.is_symlink() or sums.read_bytes() != package_checksums(recorded, debug_package).encode():
        raise ValueError("SHA256SUMS does not match the packages")
    return recorded["commit"], [package, debug_package, directory / "rad-update.json", sums]


def check_publishable(commit, tag):
    """Only the current main is released, and a version is never published twice."""
    if not shutil.which("gh"):
        raise ValueError("the GitHub CLI (gh) is required to create the release")
    git("fetch", "--quiet", "origin", "main")
    if git("rev-parse", "origin/main") != commit:
        raise ValueError("releases are built from the current main; merge into main and build there")
    if git("ls-remote", "--tags", "origin", f"refs/tags/{tag}"):
        raise ValueError(f"{tag} already exists; raise version or pkgrel in packaging/release.json")
    releases = run("gh", "release", "list", "--repo", REPOSITORY, "--limit", "1000",
                   "--json", "tagName", capture_output=True, text=True).stdout
    if any(release["tagName"] == tag for release in json.loads(releases)):
        raise ValueError(f"a release for {tag} already exists, possibly as a draft")


def publish(directory=None, draft=True, plan=False):
    """Create the GitHub release of the current main with its verified packages and metadata."""
    source = release_source()
    version = f"{source['version']}-{source['pkgrel']}"
    tag = f"v{version}"
    if directory is None:
        if git("status", "--porcelain", "--untracked-files=normal"):
            raise ValueError("dirty source tree: releases are built from a clean checkout of main")
        commit = git("rev-parse", "HEAD")
        check_publishable(commit, tag)
        if plan:
            print(f"{tag}: build {commit} and create release 'RAD {version}'"
                  f"{' as a draft' if draft else ''} in {REPOSITORY}")
            return
        directory = build()
    commit, assets = release_assets(directory)
    check_publishable(commit, tag)
    if plan:
        print(f"{tag}: create release 'RAD {version}' from {directory}{' as a draft' if draft else ''}")
        return
    url = run("gh", "release", "create", tag, "--repo", REPOSITORY, "--target", commit,
              "--title", f"RAD {version}", "--notes", "", *(["--draft"] if draft else []),
              *map(str, assets), capture_output=True, text=True).stdout.strip()
    print(url)
    if draft:
        print("Draft release: publish it on GitHub to offer it in Settings > Updates.")


@contextlib.contextmanager
def validation_lock():
    (ROOT / "target").mkdir(exist_ok=True)
    with (ROOT / "target/rad-validation.lock").open("w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    meta = commands.add_parser("metadata", help="validate package and emit rad-update.json on stdout")
    meta.add_argument("--package", type=Path, required=True)
    meta.add_argument("--commit", required=True)
    layout = commands.add_parser("stage", help="assemble production layout; no build or installation")
    layout.add_argument("--bin-dir", type=Path, required=True)
    layout.add_argument("--output", type=Path, required=True)
    package_build = commands.add_parser("build", help="build an Arch binary package without installing or publishing")
    package_build.add_argument("--development", action="store_true", help="allow dirty source; emit no public update metadata")
    package_build.add_argument("--plan", action="store_true", help="check source/base and print intended build without executing it")
    package_build.add_argument("--reuse-build", action="store_true", help="development only: use existing binaries, not release evidence")
    release = commands.add_parser("publish", help="build the current main and create its GitHub release (draft by default)")
    release.add_argument("--dist", type=Path, help="publish this verified production build instead of building")
    release.add_argument("--publish", action="store_true", help="publish at once instead of creating a draft")
    release.add_argument("--plan", action="store_true", help="run the checks and print the intended release only")
    args = parser.parse_args()
    if args.command == "metadata":
        print(json.dumps(metadata(args.package, args.commit), indent=2))
    elif args.command == "stage":
        stage(args.bin_dir, args.output)
    elif args.command == "build":
        with validation_lock():
            build(args.development, args.plan, args.reuse_build)
    elif args.command == "publish":
        with validation_lock():
            publish(args.dist, draft=not args.publish, plan=args.plan)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f"RAD release: {error}", file=sys.stderr)
        sys.exit(1)
