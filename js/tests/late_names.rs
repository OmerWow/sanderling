//! Strict code gives a value to a global variable that comes or goes while the value is made. V8 gave the expected results.

use j8builtins::Builtins;
use j8executor::Executor;
use j8framework::{CreateParams, Isolate, Source};
use j8platform::DefaultPlatform;

#[test]
fn names_are_looked_for_when_they_are_written() {
    let platform = DefaultPlatform::default();
    let executor = Executor::default();
    let mut isolate = Isolate::new(&platform, CreateParams::default());
    let context = isolate.create_context(&Builtins);
    executor.eval_module(&mut isolate, &context, &Source { text: include_str!("late_names.mjs"), file: "./late_names.mjs" }).expect("a module");
    let result = isolate.enter(&context, &executor, |a| {
        let result = a.get_named(a.context.global.into(), "result").expect("a result");
        String::from(&**a.to_string(result).expect("a string"))
    });
    for (made, expected) in result.lines().zip(include_str!("late_names.txt").lines()) {
        assert_eq!(made, expected);
    }
    assert_eq!(result.lines().count(), include_str!("late_names.txt").lines().count());
}
