"""Signs the Windows programs with Microsoft's Artifact Signing, so that Windows can say who made them.

    python packaging/signing.py

makes that ready on GitHub's Windows machine, for `package.py` in the steps after it. Whom to sign as
is in packaging/signing.json. Without that file, nothing is signed. There is no secret: GitHub says
to Microsoft which repository and branch asks, and Microsoft keeps the key of the certificate.

With --try it signs a program of Windows instead, to find out before a long build whether that works.

updater/README.md says what has to exist at Microsoft first.
"""

import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import time
import urllib.request
import zipfile
from pathlib import Path

SETTINGS = Path(__file__).resolve().parent / "signing.json"
# What signtool asks for signatures, instead of a certificate on this machine.
CLIENT = "https://api.nuget.org/v3-flatcontainer/microsoft.artifactsigning.client/1.0.151/microsoft.artifactsigning.client.1.0.151.nupkg"
CLIENT_SHA256 = "35375a4bc4e1102da729fc3d8d9925f774c3baae6b8b7ff6398d948ca9ab0d8a"
SERVICE = "https://codesigning.azure.net/.default"
# The certificates are good for three days. The time in the signature makes it last.
CLOCK = "http://timestamp.acs.microsoft.com"

# For package.py: what signtool is told about the certificate, one argument on each line, and the
# name that must come out.
CERTIFICATE = "SANDERLING_SIGN_WITH"
PUBLISHER = "SANDERLING_SIGN_AS"


def is_on():
    return bool(os.environ.get(CERTIFICATE))


def signtool():
    kits = Path(os.environ["ProgramFiles(x86)"], "Windows Kits", "10", "bin")
    found = {
        tuple(map(int, path.parts[-3].split("."))): path for path in kits.glob("10.*/x64/signtool.exe")
    }
    if not found or max(found) < (10, 0, 22621, 755):
        sys.exit("Signing needs signtool from a Windows SDK of 10.0.22621.755 or later")
    return str(found[max(found)])


def sign(*programs):
    """Signs programs in place, and checks them as Windows will. Does nothing if signing is off."""
    if not is_on():
        return
    tool, names = signtool(), [str(program) for program in programs]
    command = [
        tool, "sign", "/v", "/fd", "SHA256", "/tr", CLOCK, "/td", "SHA256",
        "/d", "Sanderling", "/du", "https://sanderlingbrowser.com",
        *os.environ[CERTIFICATE].splitlines(), *names,
    ]
    for wait in (10, 60, None):
        if subprocess.run(command).returncode == 0:
            break
        if wait is None:
            sys.exit("The programs could not be signed")
        time.sleep(wait)
    for name in names:
        # /tw makes a missing time an error too.
        check = subprocess.run(
            [tool, "verify", "/pa", "/tw", "/v", name], stdout=subprocess.PIPE, encoding="utf-8", errors="replace"
        )
        # The first chain is the signature's, from its root down. The second is the clock's.
        chain = check.stdout.split("The signature is timestamped")[0]
        signers = re.findall(r"^\s*Issued to: (.+?)\s*$", chain, re.M)
        if check.returncode or not signers or signers[-1] != os.environ[PUBLISHER]:
            print(check.stdout)
            sys.exit(f"{name} is not signed as {os.environ[PUBLISHER]}")


def fetch(address, headers=()):
    with urllib.request.urlopen(urllib.request.Request(address, headers=dict(headers)), timeout=60) as answer:
        return answer.read()


def get_client(folder):
    package = fetch(CLIENT)
    if hashlib.sha256(package).hexdigest() != CLIENT_SHA256:
        sys.exit("Microsoft's client for signing is not the one we know")
    with zipfile.ZipFile(io.BytesIO(package)) as files:
        files.extractall(folder)
    return folder / "bin" / "x64" / "Azure.CodeSigning.Dlib.dll"


def sign_in(tenant, client):
    """Swaps GitHub's word on what runs here for an hour of signing."""
    answer = fetch(
        os.environ["ACTIONS_ID_TOKEN_REQUEST_URL"] + "&audience=api://AzureADTokenExchange",
        {"Authorization": "Bearer " + os.environ["ACTIONS_ID_TOKEN_REQUEST_TOKEN"]},
    )
    token = json.loads(answer)["value"]
    print(f"::add-mask::{token}")
    az = shutil.which("az")
    subprocess.run(
        [az, "login", "--service-principal", "--username", client, "--tenant", tenant,
         "--federated-token", token, "--allow-no-subscriptions", "--output", "none"],
        check=True,
    )
    # GitHub's word ends after a few minutes. What we get for it now is kept, and lasts longer.
    subprocess.run([az, "account", "get-access-token", "--scope", SERVICE, "--output", "none"], check=True)


def certificate_from_service(client, folder, settings):
    """The arguments for signtool."""
    description = folder / "certificate.json"
    # Of all the ways to sign in, only the one of `sign_in`.
    others = (
        "Environment", "WorkloadIdentity", "ManagedIdentity", "SharedTokenCache", "VisualStudio",
        "VisualStudioCode", "AzurePowerShell", "AzureDeveloperCli", "InteractiveBrowser",
    )
    description.write_text(json.dumps({
        "Endpoint": settings["endpoint"],
        "CodeSigningAccountName": settings["account"],
        "CertificateProfileName": settings["profile"],
        "ExcludeCredentials": [f"{name}Credential" for name in others],
    }))
    return "/dlib", str(client), "/dmdf", str(description)


def main(is_try):
    if not SETTINGS.exists():
        print("::warning::The programs will not be signed: packaging/signing.json is missing.")
        return
    settings = json.loads(SETTINGS.read_text())
    folder = Path(os.environ["RUNNER_TEMP"], "signing")
    client = get_client(folder)
    sign_in(settings["tenant"], settings["client"])
    arguments = "\n".join(certificate_from_service(client, folder, settings))
    if is_try:
        os.environ.update({CERTIFICATE: arguments, PUBLISHER: settings["publisher"]})
        sign(shutil.copy(Path(os.environ["SystemRoot"], "System32", "where.exe"), folder))
        return
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as output:
        output.write(f"{CERTIFICATE}<<END\n{arguments}\nEND\n{PUBLISHER}={settings['publisher']}\n")


if __name__ == "__main__":
    main("--try" in sys.argv[1:])
