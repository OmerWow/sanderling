# A record of what runs often

The compiler makes the code that runs often fast, and the rest small, when it knows which is which. `often.profdata.xz`
says so: it was recorded while the browser opened pages (profile-guided optimization, as in Chrome and Firefox). It holds
only counters of our own code, nothing of the pages.

One record serves Windows, macOS and Linux. `wrapper.rs` makes that possible: it gives each crate the same names
everywhere. What is only on one system, or has changed since the record was made, is built as without a record. So it
need not be made anew for each version, but now and then.

The browser builds without all this too, with plain `cargo build --profile preview --bin sanderling`. It does the same
then, and is about a tenth slower.

## Using it

    python3 packaging/profile/build.py --profile preview --locked --bin sanderling

It takes the arguments of `cargo build`, and ends with an error if the names in the record are not those of the build.

## Making it

With the profile of the downloads:

    PROFILE_RECORD=/tmp/record python3 packaging/profile/build.py \
        --profile preview --locked --target x86_64-unknown-linux-gnu --bin sanderling

`--target` keeps what only runs during the build out of it. Open pages in that program with the sandbox off
(`"sandbox": false` in settings.json) and SANDERLING_PROCESSES=0, or page processes can't write, and close the window:
the record is written when the program ends. Then:

    llvm-profdata merge --sparse -o often.profdata /tmp/record/*.profraw
    xz -k often.profdata

`--sparse` leaves out what never ran. The recording program takes about twice as long for a page. Look into the file
before it is published: it should hold names of functions only (`strings often.profdata`).

`llvm-profdata` is in the component `llvm-tools` of the toolchain, below `lib/rustlib/*/bin`.
