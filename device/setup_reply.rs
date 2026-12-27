// One row from the setup probe. Check padding on the worker. A
// nonzero padding word makes the returned worker id invalid, regardless
// of the other fields. Only the host validates the actual DMA address.
#[inline(always)]
fn reply(row: [u32; 16], head: u32, tail: u32) -> [u32; 8] {
    let mut nonzero = 0u32;
    for v in &row[6..] {
        nonzero |= *v;
    }
    [
        row[0],
        row[1],
        row[2],
        row[3],
        if nonzero == 0 { row[4] } else { u32::MAX },
        row[5],
        head,
        tail,
    ]
}
