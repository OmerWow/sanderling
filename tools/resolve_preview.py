"""Pin the packaged Windows and Linux executables before starting a new comparison."""
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tarfile
import urllib.request
import zipfile


def check(ok, message):
    if not ok:
        raise ValueError(message)


def inspect(data, name):
    windows = name.endswith(".zip")
    target = "sanderling.exe" if windows else "sanderling"
    archive = zipfile.ZipFile(io.BytesIO(data)) if windows else tarfile.open(fileobj=io.BytesIO(data), mode="r:xz")
    with archive:
        paths = archive.namelist() if windows else archive.getnames()
        exes = [p for p in paths if PurePosixPath(p).name == target]
        check(len(exes) == 1, f"Expected one {target}")
        with (archive.open(exes[0]) if windows else archive.extractfile(exes[0])) as binary:
            return hashlib.file_digest(binary, "sha256").hexdigest()


def main(tag, revision):
    release = json.loads(Path("release.json").read_bytes())
    check(re.fullmatch(r"v0\.1\.0-preview\.[0-9]+", tag), "Expected a numbered preview")
    check(not release["draft"] and not release["prerelease"] and release["tag_name"] == tag,
          f"Latest published version is {release['tag_name']}, expected {tag}")
    repo = "https://github.com/sanderlingbrowser/sanderling"
    remote = subprocess.check_output(["git", "ls-remote", "--tags", repo, "refs/tags/" + tag], text=True)
    check(remote.split() == [revision, "refs/tags/" + tag], "Release tag moved")
    meta = {"tag": tag, "revision": revision, "published": release["published_at"]}
    for platform, ext in (("windows", ".zip"), ("linux", ".tar.xz")):
        name = f"sanderling-{tag[1:]}-{platform}-x64{ext}"
        item, = [a for a in release["assets"] if a["name"] == name]
        url = f"{repo}/releases/download/{tag}/{name}"
        check(item["browser_download_url"] == url, "Unexpected download URL")
        with urllib.request.urlopen(url, timeout=75) as response:
            data = response.read()
        digest = hashlib.sha256(data).hexdigest()
        check("sha256:" + digest == item["digest"] and len(data) == item["size"], "Package mismatch")
        meta[platform] = {"name": name, "archive": digest, "exe": inspect(data, name)}
        print(platform, meta[platform]["archive"], meta[platform]["exe"])
    Path("verified.json").write_text(json.dumps(meta, indent=2) + "\n")


if __name__ == "__main__":
    main(*sys.argv[1:])
