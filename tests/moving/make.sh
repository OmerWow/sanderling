#!/bin/sh
# Makes the profiles for tests/moving.rs with a real Chromium: one with LevelDB, and one with
# SQLite, which Chromium is changing to. It needs Node with Playwright.
set -e
here=$(cd "$(dirname "$0")" && pwd)
id=dnmgpdiihkbblfhkhhmahoajmmlchkcn
sqlite=--enable-features=IdbSqliteBackingStore,DomStorageSqlite,DomStorageSqliteMigration
for kind in leveldb sqlite; do
    work=$(mktemp -d)
    if [ $kind = sqlite ]; then flags=$sqlite; else flags=; fi
    node "$here/fill.js" "$here/extension" "$work" $id "$flags"
    rm -rf "${here:?}/$kind"
    mkdir "$here/$kind"
    for part in IndexedDB "Local Storage" LocalStorage LocalStorage-wal "DNR Extension Rules" \
        "Local Extension Settings" "Sync Extension Settings"; do
        if [ -e "$work/Default/$part" ]; then cp -r "$work/Default/$part" "$here/$kind/"; fi
    done
    # Only what is about the extension, as if it were from the store.
    node -e '
        const [, from, to, id] = process.argv;
        const about = JSON.parse(require("fs").readFileSync(from)).extensions.settings[id];
        Object.assign(about, { location: 1, path: `${id}/1.2.0_0` });
        const settings = JSON.stringify({ extensions: { settings: { [id]: about } } }, null, 1);
        require("fs").writeFileSync(to, settings);
    ' "$work/Default/Preferences" "$here/$kind/Preferences" $id
    find "$here/$kind" \( -name LOG -o -name LOG.old -o -name LOCK \) -delete
    rm -rf "$work"
done
