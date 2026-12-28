//! Controlled counterexample: reversible input edits can affect protected output.
use smidja_core::{GuardFailure, guard};
use std::process::Command;

fn render(amplitude: f32, effect: &str) -> Vec<u8> {
    let source = format!(r"aevalsrc=if(eq(n\,134399)\,{amplitude}\,0):s=48000:d=4");
    let output = Command::new("ffmpeg")
        .args([
            "-nostdin", "-v", "error", "-f", "lavfi", "-i", &source, "-af", effect, "-ac", "1",
            "-f", "f32le", "-",
        ])
        .output()
        .expect("requires FFmpeg");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout.len() % 4, 0);
    output.stdout
}

fn main() {
    for effect in ["anull", "aecho=0.8:0.8:10:0.5"] {
        let a = render(0., effect);
        let b = render(0.5, effect);
        let restored = render(0., effect);
        assert!(a == restored);
        let (before, after) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
        let changed = before
            .iter()
            .zip(after)
            .enumerate()
            .filter_map(|(i, (x, y))| (x != y).then_some(i))
            .collect::<Vec<_>>();
        let check = guard(before, after, 67200..134400);
        if effect == "anull" {
            assert_eq!(changed, [134399]);
            assert_eq!(check, Ok(()));
        } else {
            assert_eq!(changed, [134399, 134879]);
            assert_eq!(check, Err(GuardFailure::Changed(134879)));
        }
        println!("{effect}: restored=true, changed={changed:?}, guard={check:?}");
    }
}
