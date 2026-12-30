//! Standalone J8 checks on a disposable runner. No browser consumes these builds.
use j8::builtins::Builtins;
use j8::cranelift::Cranelift;
use j8::executor::Executor;
use j8::frame::{CreateParams, Isolate, Source};
use j8::platform::DefaultPlatform;

fn run() {
    let platform = DefaultPlatform::default();
    for (script, expected) in [
        (include_str!("../tests/j8-loop-helpers.js"), "helpers ok"),
        (include_str!("../tests/j8-call-windows.js"), "windows ok"),
        (include_str!("../tests/j8-dispatch.js"), "16384,8192,2048,16444,58691878"),
        (include_str!("../tests/j8-cold.js"), "112687500"),
        (include_str!("../tests/j8-property-keys.js"), "keys ok"),
        (include_str!("../tests/j8-fast-paths.js"), "98800,4701,2000,12000"),
    ] {
        let executor = Executor::default().with_wasm_tier(Cranelift::after(32));
        let mut isolate = Isolate::new(&platform, CreateParams::default());
        let context = isolate.create_context(&Builtins);
        let text = format!("globalThis.answer = (\n{}\n);", script.trim().trim_end_matches(';'));
        executor.eval(&mut isolate, &context, &Source { text: &text, file: "compiler.js" }).expect("script");
        isolate.enter(&context, &executor, |scope| {
            let answer = scope.get_named(scope.context.global.into(), "answer").expect("value");
            let value = String::from(&**scope.to_string(answer).expect("text"));
            assert_eq!(value, expected);
        });
    }
}

fn main() {
    std::thread::Builder::new().stack_size(16 << 20).spawn(run).unwrap().join().unwrap();
}
