// The lights of a meter: columns of small blocks that light up whole, the
// highest of late staying lit a while, the unlit ones just visible.
fn vz_style(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let half_w = max(slot - clamp(slot * 0.2, 1.5, 4.0), 1.0) * 0.5;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let block = max(u.viz.more.x, 2.0);
    let rows = floor((at.reach + at.lift) / block);
    let row = floor(at.up / block);
    if row >= rows {
        return vec4<f32>(0.0);
    }
    let h = at.lift + vz(0, i32(i)) * at.reach;
    let lit_rows = max(round(h / block), 1.0);
    let peak_row = round((at.lift + vz(1, i32(i)) * at.reach) / block) - 1.0;
    let sd = vz_box(vec2<f32>(at.x - (i + 0.5) * slot, at.up - (row + 0.5) * block), vec2<f32>(half_w, block * 0.5 - min(block * 0.14, 1.5)), min(block * 0.2, 1.5));
    let cover = vz_cover(sd);
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    let high = row / max(rows - 1.0, 1.0);
    let lit = step(row + 0.5, lit_rows);
    let top = step(lit_rows - 1.5, row) * lit;
    let peak = (1.0 - lit) * step(abs(row - peak_row), 0.5);
    let tone = vz_hot(mix(c * 0.72, vz_hot(c, 0.3), high), top * (0.15 + 0.45 * at.beat) + peak * 0.4);
    // The unlit ones fade out towards the top, so the meter has no edge there.
    var out = vec4<f32>(tone, 1.0) * cover * (0.08 * (1.0 - high * high) + 0.83 * lit + 0.6 * peak) * at.ink;
    vz_spark = vec4<f32>(tone, 1.0) * cover * max(max(top, peak) * 0.6, lit * (0.15 + 0.3 * high));
    // Lit blocks shine into the gaps round them.
    out += vec4<f32>(c * exp(-max(sd, 0.0) / 2.5) * (1.0 - cover) * lit * at.glow * (0.14 + 0.1 * at.beat), 0.0);
    return out;
}
