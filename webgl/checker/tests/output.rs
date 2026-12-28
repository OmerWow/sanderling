//! How shaders are printed.

mod common;

use common::*;
use sanderling_glsl::*;

fn print(before: &str, body: &str) -> String {
    let report = check_body(before, body);
    report.text.unwrap_or_else(|| panic!("{}", report.log))
}

/// What a body prints, without what stands around it.
fn print_body(before: &str, body: &str) -> String {
    let text = print(before, body);
    let (_, body) = text.split_once("void main() {\n").unwrap();
    body.trim_end().trim_end_matches('}').trim_end().into()
}

#[test]
fn prints_plain_shaders() {
    let before = "#define SIZE 2\n\
        layout(std140) uniform Block { mat4 m; vec4 list[SIZE]; } block;\n\
        struct Light { vec3 color; };\n\
        uniform Light lights[SIZE];\n\
        in vec2 uv;\n\
        float unused() { return 1.0; }\n\
        vec3 shade(const in Light light, inout float k) { k *= 0.5; return light.color * k; }";
    let body = "float k = uv.x;\n\
        for (int i = 0; i < SIZE; ++i) o.rgb += shade(lights[i], k);\n\
        o.a = block.list[1].w;";
    assert_eq!(
        print(before, body),
        "#version 300 es\n\
         out highp vec4 _uo;\n\
         layout(std140) uniform _uBlock{\n  \
         layout(column_major) highp mat4 _um;\n  \
         highp vec4 _ulist[2];\n\
         } _ublock;\n\
         struct _uLight {\n  \
         highp vec3 _ucolor;\n\
         };\n\
         uniform _uLight _ulights[2];\n\
         in highp vec2 _uuv;\n\
         highp vec3 _ushade(in _uLight _ulight, inout highp float _uk) {\n\
         _uk *= 0.5;\n\
         return _ulight._ucolor * _uk;\n\
         }\n\
         void main() {\n\
         highp float _uk = _uuv.x;\n\
         for (mediump int _ui = 0; _ui < 2; ++_ui) _uo.rgb += _ushade(_ulights[_ui], _uk);\n\
         _uo.a = _ublock._ulist[1].w;\n\
         }\n"
    );
}

#[test]
fn works_out_constants() {
    let value = |expression: &str| {
        let printed = print_body("", &format!("o.x = float({expression});"));
        let value = printed.strip_prefix("_uo.x = ").unwrap();
        value.strip_suffix(';').unwrap().to_owned()
    };
    for (expression, expected) in [
        ("1 + 2 * 3", "7.0"),
        ("-7 / 2", "(-3.0)"),
        ("0xFFu >> 4", "15.0"),
        ("vec3(1, 2, 3).zyx[0]", "3.0"),
        ("mat2(1, 2, 3, 4)[1][0]", "3.0"),
        ("float[3](5.0, 6.0, 7.0)[2]", "7.0"),
        ("float[3](5.0, 6.0, 7.0).length()", "3.0"),
        ("dot(vec2(1, 2), vec2(3, 4))", "11.0"),
        ("max(2, 5) == 5 ? 1.5 : 2.5", "1.5"),
        ("mat2(2.0) == mat2(2, 0, 0, 2)", "1.0"),
    ] {
        assert_eq!(value(expression), expected, "{expression}");
    }
}

#[test]
fn puts_constants_in_place() {
    let body = "const float a[2] = float[](1.0, 2.0);\n\
        const vec2 b = vec2(a[1]);\n\
        o.xy = b * o.zw - -b.x - - o.x;\n\
        o.x = a[int(o.y)];";
    assert_eq!(
        print_body("", body),
        "const highp float _ua[2] = float[2](1.0, 2.0);\n\
         ;\n\
         _uo.xy = vec2(2.0) * _uo.zw - (-2.0) - -_uo.x;\n\
         _uo.x = _ua[int(_uo.y)];"
    );
}

#[test]
fn moves_structs_out_of_functions() {
    let before = "struct S { float a; };";
    let text = print(
        before,
        "struct S { int b; };\nS s = S(1);\no.x = float(s.b);",
    );
    assert!(text.contains("struct _uS {"), "{text}");
    assert!(
        text.contains("struct s1_S {\n  mediump int _ub;\n};\n"),
        "{text}"
    );
    assert!(text.contains("s1_S _us = s1_S(1);"), "{text}");
}

#[test]
fn leaves_out_what_is_not_called() {
    let before = "float a() { return 1.0; }\nfloat b();\nfloat c() { return b(); }\n\
        float b() { return a() + o.x; }";
    let text = print(before, "o.y = c();");
    let place = |name: &str| text.find(&format!("{name}() {{")).unwrap();
    assert!(place("_ua") < place("_ub") && place("_ub") < place("_uc"));
    let text = print(before, "o.y = a();");
    assert!(!text.contains("_ub"));
}

#[test]
fn prints_the_older_version() {
    let settings = settings(Stage::Vertex, false);
    let source = "#pragma STDGL invariant(all)\n\
        attribute vec3 position; varying vec2 uv; uniform mat4 view;\n\
        void main() { uv = position.xy; gl_Position = view * vec4(position, 1); }";
    assert_eq!(
        check(source, &settings).text.unwrap(),
        "invariant gl_Position;\n\
         attribute highp vec3 _uposition;\n\
         varying highp vec2 _uuv;\n\
         uniform highp mat4 _uview;\n\
         void main() {\n\
         _uuv = _uposition.xy;\n\
         gl_Position = _uview * vec4(_uposition, 1);\n\
         }\n"
    );
}
