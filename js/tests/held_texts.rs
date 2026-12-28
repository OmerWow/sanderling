//! Large texts that nobody has any more go away also while a built-in function waits for a script, and `substr` does not copy its text.

use core::num::NonZeroUsize;

use j8builtins::Builtins;
use j8executor::Executor;
use j8framework::{CreateParams, Isolate, Source};
use j8platform::{DefaultPlatform, Held};

// What a built-in function holds is found by asking this allocator.
#[global_allocator]
static ALLOCATOR: sanderling_memory::Allocator = sanderling_memory::Allocator;

const MIB: usize = 1 << 20;

/// Runs `text`, which leaves a string in `result`, and gives that and the bytes that the heap has at the end.
fn run(text: &str, collect_threshold: usize) -> (String, usize) {
    let platform = DefaultPlatform::default();
    let executor = Executor::default();
    executor.held_words.set(Some(Held::words));
    let mut isolate = Isolate::new(&platform, CreateParams { collect_threshold: NonZeroUsize::new(collect_threshold), ..CreateParams::default() });
    let context = isolate.create_context(&Builtins);
    executor.eval(&mut isolate, &context, &Source { text, file: "held_texts.js" }).expect("the script runs");
    isolate.enter(&context, &executor, |a| {
        let global = a.context.global;
        let result = a.get_named(global.into(), "result").expect("a result");
        (String::from(&**a.to_string(result).expect("a string")), a.heap_used())
    })
}

#[test]
fn large_texts_go_beneath_a_native_function() {
    // 400 MiB in all. The loop runs in a function that `replace` calls, which waits in Rust.
    let (result, used) = run(
        "var text = 'abcdefgh'.repeat(1 << 17), units = 0, result = 'a'.replace(/a/, () => { for (let i = 0; i < 400; i++) units += text.toUpperCase().length; return units / 400 })",
        8 * MIB,
    );
    assert_eq!(result, "1048576");
    assert!(used < 100 * MIB, "{} MiB are left", used / MIB);
}

#[test]
fn substr_shares_its_text() {
    // Copies would take 2,000 MiB, and nothing is collected before 4,000.
    let (result, used) = run(
        "var text = 'abcdefgh'.repeat(1 << 17), all = []; for (let i = 0; i < 2000; i++) all.push(text.substr(i)); var result = all[1999].length + all[1].slice(0, 3)",
        4000 * MIB,
    );
    assert_eq!(result, "1046577bcd");
    assert!(used < 100 * MIB, "{} MiB are used", used / MIB);
}

#[test]
fn substr_cuts_where_it_should() {
    let script = r#"
        const all = ["abcdef", "aé€😀z", "\ud83dx\ude00", ""], places = [undefined, 0, 1, 2, 3, -1, -3, 9, -9, NaN, Infinity, -Infinity, 1.7];
        let wrong = "";
        for (const text of all) for (const from of places) for (const count of places) {
            const units = text.split(""), whole = x => Math.trunc(x) || 0;
            const start = whole(from) < 0 ? Math.max(units.length + whole(from), 0) : Math.min(whole(from), units.length);
            const left = units.length - start, end = start + Math.min(Math.max(count === undefined ? left : whole(count), 0), left);
            const right = units.slice(start, end).join("");
            if (text.substr(from, count) !== right) wrong += JSON.stringify([text, String(from), String(count), text.substr(from, count), right]);
        }
        var result = wrong || "none";
    "#;
    assert_eq!(run(script, 8 * MIB).0, "none");
}
