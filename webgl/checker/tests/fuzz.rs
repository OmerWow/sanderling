//! Changes the shaders of the other tests at random for `FUZZ_SECONDS`, and watches for panics and
//! for time. Needs `--release`, and is best with these set to `true`:
//! `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS`, `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS`.

mod common;

use std::env;
use std::panic::catch_unwind;
use std::time::{Duration, Instant};

use common::*;
use sanderling_glsl::*;

const WORDS: &str = "0 1 2 3 4 7 31 32 65536 2147483647 2147483648 4294967295u 08 0x7fffffff 1.0 0.0 \
1e38 1e39 1e-45 int uint float bool vec2 vec3 vec4 ivec2 ivec4 uvec3 bvec4 mat2 mat3 mat4 mat2x3 \
sampler2D samplerCube sampler3D sampler2DShadow const uniform in out inout flat centroid invariant \
attribute varying highp precision layout(location=0) layout(std140) layout(row_major) struct void if \
else for while do switch case default break continue return discard ( ) [ ] { } ; , . ? : + - * / % \
<< >> & | ^ ~ ! && || ^^ == != < > <= >= = += -= *= /= ++ -- [0] [1] [3] .x .xy .xx .rgb .length() \
gl_Position gl_FragCoord gl_FragColor gl_FragData gl_FragDepth gl_DepthRange.near gl_MaxDrawBuffers \
texture texture2D textureOffset dFdx modf mix clamp inverse transpose packHalf2x16 main f a b x \
__LINE__ __VERSION__ \n #if #ifdef #elif #else #endif #define #undef #pragma #extension #line \
#version defined A( \\\n /* */ //";

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end.max(1)
    }
}

/// Cuts a shader into words, signs and spaces.
fn cut(source: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    let mut in_word = false;
    for letter in source.chars() {
        if !(in_word && is_word(letter)) {
            parts.push(String::new());
        }
        in_word = is_word(letter);
        parts.last_mut().unwrap().push(letter);
    }
    parts
}

fn change(random: &mut Random, parts: &mut Vec<String>, words: &[&str]) {
    let place = random.below(parts.len());
    let word = words[random.below(words.len())];
    match random.below(6) {
        _ if parts.is_empty() => parts.push(word.into()),
        0 => {
            parts.remove(place);
        }
        1 => parts.insert(place, format!(" {word} ")),
        2 => parts[place] = format!(" {word} "),
        3 => {
            let other = random.below(parts.len());
            parts.swap(place, other);
        }
        4 => parts[place] = parts[random.below(parts.len())].clone(),
        _ => {
            let end = (place + random.below(12)).min(parts.len());
            let copy = parts[place..end].to_vec();
            let target = random.below(parts.len());
            parts.splice(target..target, copy);
        }
    }
}

#[test]
#[ignore = "runs for as long as it is told"]
fn survives_changed_shaders() {
    let seconds = env::var("FUZZ_SECONDS").map_or(10, |text| text.parse().unwrap());
    let seed = env::var("FUZZ_SEED").map_or(1, |text| text.parse().unwrap());
    let cases: Vec<_> = cases()
        .into_iter()
        .map(|case| (case.settings, cut(&case.source)))
        .collect();
    let words: Vec<&str> = WORDS.split(' ').collect();
    let mut random = Random(u64::wrapping_mul(seed, 0x9E37_79B9_7F4A_7C15));
    let end = Instant::now() + Duration::from_secs(seconds);
    let (mut count, mut accepted, mut slowest) = (0, 0, Duration::ZERO);
    while Instant::now() < end {
        let (settings, parts) = &cases[random.below(cases.len())];
        let mut parts = parts.clone();
        for _ in 0..1 + random.below(5) {
            change(&mut random, &mut parts, &words);
        }
        let source = parts.concat();
        let start = Instant::now();
        let report = catch_unwind(|| check(&source, settings));
        slowest = slowest.max(start.elapsed());
        let report = report.unwrap_or_else(|_| panic!("this shader panics:\n{source}"));
        count += 1;
        accepted += usize::from(report.text.is_some());
    }
    println!("{count} shaders, {accepted} accepted, the slowest took {slowest:?}");
    assert!(slowest < Duration::from_secs(1));
}
