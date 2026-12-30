//! Interpreter-only parity, including the PC that the debugger sees.
//! The diagnostic workflow copies this file and its scripts into the executor's tests.
use j8builtins::Builtins;
use j8executor::{Action, Debugger, Executor, Paused, Reason};
use j8framework::{CreateParams, Isolate, Source};
use j8platform::DefaultPlatform;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Default)]
struct Watch(Mutex<Vec<String>>);

impl Debugger for Watch {
    fn paused(&self, p: &mut Paused<'_, '_, '_, '_>) -> Action {
        let why = match p.reason() {
            Reason::Statement => "stop",
            Reason::Step => "step",
            _ => panic!("unexpected stop"),
        };
        let stack = p.frames().into_iter()
            .map(|site| format!("{}:{}:{}", site.function, site.line, site.column))
            .collect::<Vec<_>>();
        assert!(!stack.is_empty());
        self.0.lock().unwrap().push(format!("{why}/{}", stack.join("/")));
        if why == "stop" { Action::StepOver } else { Action::Continue }
    }
}

#[test]
fn positions() {
    let platform = DefaultPlatform::default();
    let watch = Watch::default();
    let debugger = Executor::default().with_debugger(&watch);
    let mut isolate = Isolate::new(&platform, CreateParams::default());
    let context = isolate.create_context(&Builtins);
    let text = r#"
function walk(pair) {
    let sum = 0;
    for (let i = 0; i < pair.length; i++) {
        let item = pair[i];
        if (item == null) continue;
        debugger;
        sum += item;
    }
    return sum;
}
if (walk([1, null, 3]) !== 4) throw Error("wrong destination");
let copy = {};
const original = { name: 1, value: 2 };
let iterations = 0;
for (let k in original) {
    if (++iterations > 2) throw Error("repeated enumeration");
    copy[k] = original[k] + 1;
}
if (copy.name !== 2 || copy.value !== 3) throw Error("bad indexed assignment");
"#;
    debugger.eval(&mut isolate, &context, &Source {text, file:"walk.js"}).expect("debug script");
    let trace = watch.0.lock().unwrap();
    assert_eq!(trace.iter().filter(|s| s.starts_with("stop/")).count(), 2);
    assert!(trace.iter().any(|s| s.starts_with("step/")));
    println!("TRACE {}", trace.join("|"));
}

#[test]
fn dispatch() {
    let platform = DefaultPlatform::default();
    for (script, expected) in [
        (include_str!("j8-loop-helpers.js"), "helpers ok"),
        (include_str!("j8-call-windows.js"), "windows ok"),
        (include_str!("j8-dispatch.js"), "16384,8192,2048,16444,58691878"),
        (include_str!("j8-cold.js"), "112687500"),
        (include_str!("j8-property-keys.js"), "keys ok"),
        (include_str!("j8-fast-paths.js"), "98800,4701,2000,12000"),
    ] {
        let executor = Executor::default();
        let mut isolate = Isolate::new(&platform, CreateParams::default());
        let context = isolate.create_context(&Builtins);
        let text = format!("globalThis.answer = (\n{}\n);", script.trim().trim_end_matches(';'));
        let start = Instant::now();
        executor.eval(&mut isolate, &context, &Source { text: &text, file: "interpreter.js" }).expect("script");
        let us = start.elapsed().as_micros();
        isolate.enter(&context, &executor, |scope| {
            let answer = scope.get_named(scope.context.global.into(), "answer").expect("value");
            let value = String::from(&**scope.to_string(answer).expect("text"));
            assert_eq!(value, expected);
        });
        println!("OBS {us} {expected}");
    }
}
