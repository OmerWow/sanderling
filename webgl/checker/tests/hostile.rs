//! Pages can send anything, and nothing of it may panic or take long.

mod common;

use std::time::{Duration, Instant};

use common::*;
use sanderling_glsl::*;

/// Checks a shader on a thread with little stack, and returns whether it is one.
fn survives(source: String) -> bool {
    let start = Instant::now();
    let run = move || {
        check(&source, &settings(Stage::Fragment, true))
            .text
            .is_some()
    };
    let thread = std::thread::Builder::new().stack_size(STACK);
    let result = thread.spawn(run).unwrap().join().unwrap();
    let most = Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 6 });
    assert!(start.elapsed() < most, "took {:?}", start.elapsed());
    result
}

/// Threads of pages have more than this.
const STACK: usize = if cfg!(debug_assertions) {
    8 << 20
} else {
    1 << 20
};

const BEGINNING: &str = "#version 300 es\nprecision highp float; out vec4 o;\n";

fn body(body: &str) -> String {
    format!("{BEGINNING}void main() {{ {body} }}")
}

#[test]
fn deep_nesting() {
    let deep = |open: &str, inner: &str, close: &str, count: usize| {
        format!("{}{inner}{}", open.repeat(count), close.repeat(count))
    };
    for (open, inner, close) in [
        ("(", "o.x", ")"),
        ("- ", "o.x", ""),
        ("sin(", "o.x", ")"),
        ("vec4(", "o.x", ").x"),
        ("o[int(", "o.x", ")]"),
        ("true ? ", "o.x", ": 1.0"),
        ("o.x + (", "o.x", ")"),
        ("", "o.x", " + o.x"),
        ("o.x = ", "o.x", ""),
    ] {
        for count in [50, 200, 250, 300, 1000, 100_000] {
            let expression = deep(open, inner, close, count);
            let fits = survives(body(&format!("o.x = {expression};")));
            if count == 50 || count > 300 {
                assert_eq!(fits, count == 50, "{open} {close} {count}");
            }
        }
    }
    for (open, inner, close) in [
        ("{", "", "}"),
        ("if (o.x > 0.0) {", "", "}"),
        ("if (o.x > 0.0) ; else ", ";", ""),
        ("for (;;) ", ";", ""),
        ("do ", ";", "while (false);"),
        ("switch (1) { case 1: ", ";", "}"),
        ("for (;;) if (true) while (true) {", "", "}"),
    ] {
        for count in [50, 100_000] {
            let fits = survives(body(&deep(open, inner, close, count)));
            assert_eq!(fits, count == 50, "{open} {count}");
        }
    }
    survives(deep("(", "", "", 1_000_000));
    survives(format!("#if {}\n", deep("(", "1", ")", 100_000)));
    survives(format!("#if {}1\n", "!".repeat(100_000)));
}

#[test]
fn growing_macros() {
    let mut source = String::from("#define A0 1.0 +\n");
    for index in 1..64 {
        source += &format!("#define A{index} A{0} A{0}\n", index - 1);
    }
    survives(source.clone() + &body("o.x = A63 1.0;"));
    survives(source + "#if A63\n#endif\n" + &body(""));
    let source = format!(
        "#define F(x) x x\n{}1{}",
        "F(".repeat(1000),
        ")".repeat(1000)
    );
    survives(source);
    survives(format!("#define F(x) x\n{}", "F(".repeat(100_000)));
}

#[test]
fn large_types() {
    let mut source = String::from(BEGINNING);
    source += "struct S0 { float a[65536]; };\n";
    for index in 1..4 {
        let fields: String = (0..500)
            .map(|field| format!("S{} f{field}[65536];", index - 1))
            .collect();
        source += &format!("struct S{index} {{ {fields} }};\n");
    }
    assert!(!survives(
        source.clone() + "uniform S3 s; void main() { o.x = s.f0[1].f1[2].f2[3].a[4]; }"
    ));
    survives(source + "S3 f(S3 s) { return s; } void main() { }");
    survives(body("float a[2147483647];"));
    survives(body("float a[4294967295u];"));
    survives(body(&"float a[65536];".repeat(1000)));
}

#[test]
fn large_constants() {
    let mut source = String::from(BEGINNING);
    let list = |name: &str| vec![name; 1000].join(", ");
    source += &format!("const float a[1000] = float[]({});\n", list("1.0"));
    source += "struct S { float a[1000]; };\n";
    source += &format!("const S s[1000] = S[]({});\n", list("S(a)"));
    survives(source + "void main() { }");
    let many = "a == a, ".repeat(100_000);
    let array = format!("const float a[1000] = float[]({});", list("1.0"));
    survives(body(&format!("{array} bool b = ({many} true);")));
}

#[test]
fn many_names() {
    let fields: String = (0..100_000)
        .map(|index| format!("float a{index};"))
        .collect();
    let uses = "s.a99999;".repeat(50_000);
    survives(format!(
        "{BEGINNING}struct S {{ {fields} }}; uniform S s; void main() {{ {uses} }}"
    ));
    // Each function takes other types.
    let types = [
        "int", "float", "uint", "bool", "vec2", "vec3", "vec4", "ivec2",
    ];
    let functions: String = (0..32768)
        .map(|index| {
            let types: Vec<_> = (0..5)
                .map(|digit| types[index >> (3 * digit) & 7])
                .collect();
            format!("void f({}) {{}}\n", types.join(","))
        })
        .collect();
    survives(format!("{BEGINNING}{functions} void main() {{ }}"));
    let chain: String = (1..5000)
        .map(|index| format!("void f{index}() {{ f{}(); }}\n", index - 1))
        .collect();
    assert!(!survives(format!(
        "{BEGINNING}void f0() {{}}\n{chain} void main() {{ f4999(); }}"
    )));
    survives(format!("{BEGINNING}{}", "struct{int a;}".repeat(100_000)));
    survives(body(&"case 1:".repeat(100_000)));
    survives(body(&format!(
        "switch (1) {{ {} }}",
        "case 1+1:".repeat(100_000)
    )));
}

#[test]
fn odd_text() {
    for source in [
        "",
        "\0",
        "#",
        "#\n",
        "\\",
        "\\\n",
        "/",
        "/*",
        "/**",
        "//",
        "\"",
        "'",
        "é",
        "void main(){é}",
        "#version",
        "#version 300",
        "#version 300 es",
        "#if",
        "#define",
        "#define A(",
        "#line",
        "#line 2147483647\n\n\n\nx",
        "#line -2147483648\nx",
        "#line 4294967296\nx",
        "#pragma (",
        "#extension",
        "0x",
        "1e",
        "1e+",
        ".",
        "..",
        "1..1",
        "1.e99999999999",
        "\r\r\n\n\r",
        "float a = 1e99999999999999999999;",
        "int a = 99999999999999999999999;",
        "\u{feff}void main(){}",
        "#if 1 << 99\n#endif",
        "#if -2147483647 - 1 / -1\n#endif",
        "#if (-2147483647 - 1) % -1\n#endif",
    ] {
        survives(source.into());
        survives(format!("{BEGINNING}{source}"));
        survives(body(source));
    }
    for expression in [
        "-2147483648 / -1",
        "-2147483648 % -1",
        "1 / 0",
        "1 % 0",
        "1u / 0u",
        "1 << 32",
        "1 << -1",
        "1 >> 99u",
        "abs(-2147483648)",
        "int(1e38)",
        "int(0.0 / 0.0)",
        "uint(-1.0)",
        "vec2(1)[2147483647]",
        "ivec2(1)[4294967295u]",
        "clamp(1, 5, 2)",
        "sqrt(-1.0)",
        "normalize(vec2(0))",
        "inverse(mat2(0))",
        "unpackHalf2x16(4294967295u)",
        "mod(1.0, 0.0)",
        "intBitsToFloat(-1)",
        "packSnorm2x16(vec2(1e38, -1e38))",
        "smoothstep(1.0, 1.0, 1.0)",
    ] {
        survives(body(&format!("{expression};")));
    }
}
