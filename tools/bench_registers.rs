// Appended only to the compiler unit tests on a disposable runner.
// The browser builds and the Speedometer files are left unchanged.
#[cfg(test)]
mod register_counts {
    use super::{Compile, DebugInfo};
    use j8bytecode::{Op, Unit};
    use j8framework::{CodeKind, Source};
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};

    fn collect(dir: &Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                collect(&path, paths);
            } else if matches!(path.extension().and_then(|s| s.to_str()), Some("js" | "mjs")) {
                paths.push(path);
            }
        }
    }

    #[test]
    fn inventory() {
        let dir = PathBuf::from(std::env::var_os("COUNT_ROOT").unwrap());
        let mut out = std::io::BufWriter::new(fs::File::create(std::env::var_os("COUNT_OUT").unwrap()).unwrap());
        let mut files = vec![];
        collect(&dir, &mut files);
        files.sort();
        assert!(!files.is_empty());
        writeln!(out, "file\tfunction\tregisters\twords\tmoves\tcalls").unwrap();
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            let relative = file.strip_prefix(&dir).unwrap().to_string_lossy();
            let src = Source { text: &text, file: &relative };
            let unit = Unit::compile(&src, CodeKind::Script, DebugInfo::Omit)
                .or_else(|_| Unit::compile_module(&src, DebugInfo::Omit).map(|(unit, _)| unit));
            let Ok(unit) = unit else {
                writeln!(out, "{relative}\tskip\t0\t0\t0\t0").unwrap();
                continue;
            };
            for (i, f) in unit.functions.iter().enumerate() {
                let (mut moves, mut calls) = (0, 0);
                for w in f.code.insns.iter() {
                    match w.check().expect("valid bytecode") {
                        Op::Mov => moves += 1,
                        Op::Call | Op::CallNamed | Op::CallGlobal | Op::Construct => calls += 1,
                        _ => {},
                    }
                }
                writeln!(out, "{relative}\t{i}\t{}\t{}\t{moves}\t{calls}", f.code.registers, f.code.insns.len()).unwrap();
            }
        }
        out.flush().unwrap();
    }
}
