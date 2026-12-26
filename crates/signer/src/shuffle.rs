/// The scripts' shuffle, driven by a linear congruential generator.
pub fn shuffle<T>(items: &mut [T], seed: u32) {
    let mut state = seed;
    for last in (1..items.len()).rev() {
        state = state.wrapping_mul(1_664_525).wrapping_add(0x3c6e_f35f);
        let chosen = (u64::from(state) * (last as u64 + 1)) >> 32;
        items.swap(chosen as usize, last);
    }
}
