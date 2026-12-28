//! Checks how WebRender's shaders are made short while the browser is built.

// Part of a build script, so it cannot be used as a library.
#[path = "../engine/webrender/trim.rs"]
mod trim;

use trim::trim;

#[test]
fn only_what_main_uses_stays() {
    let source = "#version 150
// A comment, and /* one inside
#extension GL_ARB_explicit_attrib_location : require
precision highp float;
struct Used { vec2 a; }; /* A comment
over two lines */
struct Unused { vec2 a; };
uniform sampler2D sUsed, sUnused;
uniform mat4 uUnused;
layout(location = 0) out vec4 color;
flat in vec4 vColor;
const float HALF = 0.5;
const float THIRD = 1.0 / 3.0;
Used later(vec2 a);
float same(float a) { return a - -HALF; }
float same(vec2 a) { return a.x; }
void unused() { color = vec4(THIRD); }
void main(void) {
    Used used = later(vColor.xy);
    for (int i = 0; i < 2; ++i) { color += texture(sUsed, used.a) * same(1.); }
}
Used later(vec2 a) { return Used(a); }
";
    let expected = "#version 150
#extension GL_ARB_explicit_attrib_location : require
precision highp float;
struct Used{
vec2 a;
}
;
uniform sampler2D sUsed,sUnused;
layout(location=0)out vec4 color;
flat in vec4 vColor;
const float HALF=0.5;
Used later(vec2 a);
float same(float a){
return a- -HALF;
}
float same(vec2 a){
return a.x;
}
void main(void){
Used used=later(vColor.xy);
for(int i=0;i<2;++i){
color+=texture(sUsed,used.a)*same(1.);
}
}
Used later(vec2 a){
return Used(a);
}
";
    assert_eq!(trim(source).unwrap(), expected);
}

fn body(text: &str) -> String {
    let result = trim(&format!("#version 300 es\n{text}")).unwrap();
    let body = result.split_once("void main(){\n").unwrap().1;
    body.strip_suffix("}\n").unwrap().replace('\n', "")
}

#[test]
fn macros_are_put_in() {
    let macros = "
#define WIDTH 1024U
#define SQUARE(x) ((x) * (x))
#define PAIR(a, b) \\
    a = SQUARE(b); \\
    b = 0
#define SELF SELF + 1
";
    let main = "void main() { a = WIDTH; PAIR(c,
f(d, e)); SELF; SQUARE; }";
    assert_eq!(
        body(&format!("{macros}{main}")),
        "a=1024U;c=((f(d,e))*(f(d,e)));f(d,e)=0;SELF+1;SQUARE;"
    );
    // Only from where it stands.
    assert_eq!(
        body("void main() { A;\n#define A 1\nA;\n#undef A\nA;\n#define A 2\nA; }"),
        "A;1;A;2;"
    );
}

#[test]
fn conditions_choose_lines() {
    let chosen = |condition: &str| {
        body(&format!(
            "#define ON\n#define TWO 2\nvoid main() {{\n#if {condition}\n#ifdef ON\nyes;\n#else\nno;\n\
             #endif\n#elif defined ON\n#ifndef ON\nno;\n#endif\nother;\n#else\nno;\n#endif\n}}"
        ))
    };
    for condition in [
        "1",
        "defined(ON) && !defined(OFF)",
        "defined OFF || TWO == 2",
        "__VERSION__ != 100",
        "GL_ES == 1",
        "(defined(OFF) || defined(ON)) && !(TWO == 3)",
    ] {
        assert_eq!(chosen(condition), "yes;", "{condition}");
    }
    for condition in ["0", "OFF", "!defined(ON)", "defined(ON) && OFF"] {
        assert_eq!(chosen(condition), "other;", "{condition}");
    }
}

#[test]
fn what_is_not_known_is_an_error() {
    for text in [
        "void main() {}\n#pragma optimize(off)",
        "void main() {}\n#if 1",
        "#if A > 1\n#endif\nvoid main() {}",
        "#define JOIN(a, b) a ## b\nvoid main() {}",
        "#define TWO(a, b) a\nvoid main() { TWO(1); }",
        "void main() {",
        "void other() {}",
    ] {
        assert!(trim(&format!("#version 150\n{text}")).is_err(), "{text}");
    }
    assert!(trim("void main() {}").is_err());
}
