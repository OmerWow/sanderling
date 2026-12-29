"""Collect build profiles from self-contained pages on a disposable GitHub VM."""

from http.server import HTTPServer
from pathlib import Path
import base64
import os
import subprocess
import sys
import threading

from bench_jit import Page
from bench_speedometer import Browser


class LocalPage(Page):
    def end_headers(self):
        self.send_header("Content-Security-Policy",
                         "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'")
        super().end_headers()


# A local mailbox exercising filtering, sorting, focus, text edits, canvas and events.
MAIL = b"""<!doctype html><meta charset=utf-8><title>loading</title>
<style>
body { font: 15px system-ui; display: grid; grid-template-columns: 12em 1fr; }
button { background: white; border: 0; display: block; padding: .75em; text-align: left; width: 100%; }
button:nth-child(even) { background: #eff4fa }
button[aria-pressed=true] { background: #ccdcf8 }
small { float: right }
</style><aside><input type=search><canvas width=160 height=64></canvas></aside>
<main><h1>Mail</h1><nav></nav><textarea></textarea></main>
<script>
const folders = ['shipping', 'office', 'travel', 'design', 'events'];
const mail = Array.from({length: 850}, (_,n) => ({
    id:n, folder:folders[n % folders.length], date:(n*17) % 289,
    subject:'Message ' + n, tags:new Set([n % 8, n % 13]), seen:false
}));
const nav = document.querySelector('nav'), q = document.querySelector('input');
const preview = document.querySelector('textarea');
const ctx = document.querySelector('canvas').getContext('2d');
let selected;
function render() {
    const view = mail.filter(m => m.folder.includes(q.value)).sort((a,b) => b.date-a.date);
    const rows = view.slice(0,40).map(m => {
        const row = document.createElement('button');
        row.dataset.id = m.id;
        row.innerHTML = '<small>' + m.date + '</small><b>' + m.folder + '</b> ' + m.subject;
        return row;
    });
    nav.replaceChildren(...rows);
    ctx.clearRect(0,0,160,64);
    for (let i=0; i<32; i++) {
        ctx.fillStyle = i % 2 ? '#51659c' : '#8facc7';
        ctx.fillRect(5*i,64,4,-(view[i].date % 64));
    }
    selected = null;
}
nav.addEventListener('click', e => {
    const row = e.target.closest('button');
    if (selected) selected.removeAttribute('aria-pressed');
    row.setAttribute('aria-pressed', 'true');
    const m = mail[Number(row.dataset.id)];
    m.seen = true;
    preview.value = m.subject + ' (' + Array.from(m.tags).join(', ') + ')';
    selected = row;
});
q.addEventListener('input', render);
function edit(n) {
    q.value = folders[n % folders.length];
    q.dispatchEvent(new Event('input'));
    for (let i=0; i<16; i++) nav.children[(i*7+n)%40].click();
    preview.focus();
    preview.setSelectionRange(0, 7);
    preview.setRangeText('Re:');
    return nav.children.length === 40 && nav.offsetHeight>0 && preview.value.startsWith('Re:');
}
render();
document.title = 'mail ready';
</script>"""


def collect(server, exe):
    # The repository profile recorder needs to write counters at exit. Scope
    # single-process mode only to this VM's recorder and its local fixtures.
    raw = Path("raw").resolve()
    raw.mkdir(exist_ok=True)
    env = dict(os.environ, SANDERLING_PROCESSES="0", LLVM_PROFILE_FILE=str(raw/"browser-%p-%m.profraw"))
    with open("record.log", "wb") as err, subprocess.Popen(
        [str(exe.resolve()), "--mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=err, env=env, encoding="utf8", text=True,
    ) as proc:
        try:
            browser = Browser(proc)
            for page in ("article", "mail", "app", "mail", "article"):
                browser.call("open", url=f"http://127.0.0.1:{server.server_port}/{page}")
                title = browser.evaluate("document.title")
                if title != page + " ready":
                    raise ValueError((page, title))
                if page == "mail":
                    for i in range(15):
                        if browser.evaluate(f"edit({i})") is not True:
                            raise ValueError(("mail", i))
                pic = base64.b64decode(browser.call("screenshot")["data"], validate=True)
                if len(pic) < 5000 or not pic.startswith(b"\xff\xd8"):
                    raise ValueError(page)
                print(page, title, len(pic), flush=True)
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=150)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise
    if proc.returncode or b"panicked at" in Path("record.log").read_bytes():
        raise RuntimeError("Recorder did not exit normally")
    if not list(raw.glob("browser-*.profraw")):
        raise RuntimeError("The profile runtime did not write counters")


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
        sys.exit("Run in the Windows training job.")
    with HTTPServer(("127.0.0.1", 0), LocalPage) as server:
        pages = Path(__file__).resolve().parents[1] / "pages"
        server.pages = {"/"+k: (pages/(k+".html")).read_bytes() for k in ("app", "article")}
        server.pages["/mail"] = MAIL
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            collect(server, Path(sys.argv[1]))
        finally:
            server.shutdown()
