//! Long sums, eight at a time.
//!
//! Adding floats in another order gives another answer in the last digits, so the
//! compiler will not do it unasked, and a sum of a thousand products runs one by
//! one. The order here is fixed by the code, so the answer still is too.

const LANES: usize = 8;

/// Sum of `f` over two series in step, as far as the shorter goes.
fn paired(a: &[f32], b: &[f32], f: impl Fn(f32, f32) -> f32) -> f32 {
    let n = a.len().min(b.len());
    let (whole_a, rest_a) = a[..n].as_chunks::<LANES>();
    let (whole_b, rest_b) = b[..n].as_chunks::<LANES>();
    let mut lanes = [0.0f32; LANES];
    for (x, y) in whole_a.iter().zip(whole_b) {
        for ((lane, x), y) in lanes.iter_mut().zip(x).zip(y) {
            *lane += f(*x, *y);
        }
    }
    let rest: f32 = rest_a.iter().zip(rest_b).map(|(x, y)| f(*x, *y)).sum();
    lanes.iter().sum::<f32>() + rest
}

/// Sum of products.
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    paired(a, b, |x, y| x * y)
}

/// Sum of squared differences.
pub fn distance(a: &[f32], b: &[f32]) -> f32 {
    paired(a, b, |x, y| (x - y) * (x - y))
}
