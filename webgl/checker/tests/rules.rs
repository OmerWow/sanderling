//! What is a shader and what is not.

mod common;

use common::*;
use sanderling_glsl::*;

#[test]
fn agrees_with_angle() {
    let cases = cases();
    let wrong: Vec<_> = cases
        .iter()
        .filter_map(|case| {
            let report = check(&case.source, &case.settings);
            (report.text.is_some() != case.accepted)
                .then(|| format!("{:?}\n{}", case.source, report.log))
        })
        .collect();
    assert!(cases.len() > 700);
    assert!(wrong.is_empty(), "{} differ: {wrong:#?}", wrong.len());
}

#[test]
fn is_stricter_than_angle() {
    let refused = [
        ("flat float x;", ""),
        ("centroid float x;", ""),
        ("uniform B { float a; } b[];", ""),
        ("uniform B { layout(location = 0) float a; };", ""),
        ("", "bool b; b += b;"),
        ("", "bool b = true < false;"),
        ("", "vec2 v; v %= v;"),
    ];
    for (before, body) in refused {
        let report = check_body(before, body);
        assert!(report.text.is_none(), "{before} {body}");
    }
}

#[test]
fn says_what_is_wrong_and_where() {
    let log = |body| check_body("", body).log;
    assert_eq!(
        log("float a = 1.0;\nb = a;"),
        "ERROR: 0:7: 'b' : undeclared identifier\n"
    );
    assert_eq!(
        log("float a = 1;"),
        "ERROR: 0:6: '=' : cannot convert from 'int' to 'float'\n"
    );
    assert_eq!(log("float a = 1.0"), "ERROR: 0:7: '}' : syntax error\n");
    let settings = settings(Stage::Fragment, false);
    let report = check("precision highp float;", &settings);
    assert_eq!(report.log, "ERROR: Missing main()\n");
}

#[test]
fn respects_limits_of_the_card() {
    let mut settings = settings(Stage::Fragment, true);
    settings.limits.fragment_uniform_vectors = 16;
    let shader = |count| {
        format!(
            "precision highp float; uniform vec3 a[{count}]; uniform float b[4];\
             void main() {{ gl_FragColor = vec4(a[0], b[0]); }}"
        )
    };
    // The four numbers fit beside the vectors.
    assert!(check(&shader(16), &settings).text.is_some());
    assert!(check(&shader(17), &settings).text.is_none());
}
