//! Order statistics shared by analysis and the mapping layer. Everything sorts with
//! a total order, so a NaN is filed at an end rather than panicking.

/// The upper median — the middle element once sorted — or `None` when empty.
pub fn median(values: &[f32]) -> Option<f32> {
    let mut sorted = values.to_vec();
    sort(&mut sorted);
    sorted.get(sorted.len() / 2).copied()
}

/// The value `p` of the way from the smallest to the largest, 0..1, or `None` when
/// empty.
pub fn quantile(values: &[f32], p: f32) -> Option<f32> {
    let mut sorted = values.to_vec();
    sort(&mut sorted);
    (!sorted.is_empty()).then(|| percentile(&sorted, p))
}

/// Sort ascending.
pub fn sort(values: &mut [f32]) {
    values.sort_by(f32::total_cmp);
}

/// Linear-interpolated percentile of an ascending slice, so one more frame moves
/// a bound slightly instead of stepping it.
pub fn percentile(sorted: &[f32], p: f32) -> f32 {
    debug_assert!(!sorted.is_empty(), "percentile of nothing");
    let rank = p * (sorted.len() - 1) as f32;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    sorted[lo] + (sorted[hi] - sorted[lo]) * (rank - lo as f32)
}
