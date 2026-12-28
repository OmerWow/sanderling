//! What several tests need.
#![allow(dead_code)]

use sanderling_glsl::*;

pub fn settings(stage: Stage, webgl2: bool) -> Settings {
    Settings {
        stage,
        webgl2,
        extensions: Extensions::default(),
        limits: Limits {
            vertex_attributes: 16,
            vertex_uniform_vectors: 1024,
            fragment_uniform_vectors: 1024,
            varying_vectors: 15,
            vertex_output_vectors: 16,
            fragment_input_vectors: 15,
            vertex_textures: 16,
            fragment_textures: 16,
            combined_textures: 32,
            draw_buffers: if webgl2 { 8 } else { 1 },
            least_texel_offset: -8,
            greatest_texel_offset: 7,
        },
    }
}

/// A shader whose verdict by ANGLE is known.
pub struct Case {
    pub settings: Settings,
    pub source: String,
    pub accepted: bool,
}

/// The shaders in `angle.txt`, which says how they are written.
pub fn cases() -> Vec<Case> {
    let lines = include_str!("../angle.txt").lines();
    lines
        .filter(|line| !line.starts_with('#'))
        .map(read_case)
        .collect()
}

fn read_case(line: &str) -> Case {
    let mut parts = line.splitn(3, ' ');
    let mut next = || parts.next().expect(line);
    let (verdict, beginning, rest) = (next(), next(), next());
    let has = |letter| verdict.contains(letter);
    let stage = if has('v') {
        Stage::Vertex
    } else {
        Stage::Fragment
    };
    let mut settings = settings(stage, has('2'));
    settings.extensions = Extensions {
        derivatives: has('d'),
        texture_lod: has('l'),
        frag_depth: has('z'),
    };
    let beginning = match beginning {
        "F" => "precision mediump float;",
        "G" => "#version 300 es\nprecision mediump float;out vec4 o;",
        _ => "",
    };
    Case {
        settings,
        source: format!("{beginning}{}", rest.replace("\\n", "\n")),
        accepted: verdict.starts_with('+'),
    }
}

/// Checks a fragment shader of WebGL 2 whose `main` has this body.
pub fn check_body(before: &str, body: &str) -> Report {
    let source = format!(
        "#version 300 es\nprecision highp float;\nout vec4 o;\n{before}\nvoid main() {{\n{body}\n}}"
    );
    check(&source, &settings(Stage::Fragment, true))
}
