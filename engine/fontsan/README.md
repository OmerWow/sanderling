# fontsan

A sanitiser for untrusted font files. It does what the
[OpenType Sanitizer](https://github.com/khaledhosny/ots) does: it checks every table that it
knows, leaves out all others, and writes the font again. The published crate builds that from C++.
This one is a translation to Rust, without unsafe code. WOFF2 files are unpacked by
[wuff](https://github.com/nicoburns/wuff).

`src/ots/container.rs` reads the files and puts the tables together. The other files there are
named after the tables.

## License

- fontsan: BSD 3-clause license (`LICENSE`)
- OpenType Sanitizer, from which the checks were translated: BSD 3-clause license (`LICENSE-OTS`)
