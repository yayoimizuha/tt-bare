#[inline(never)]
fn compute(id: u32, w: u32) {
    let k = rd(2);
    let epoch = w * rd(50);
    let mut step = 0;
    let mut stall = 0;
    let mut packing = 0;
    let mut reduction = 0;
    if id == 2 {
        for j in 0..AB + 6 {
            put(0xffe00000 + 4 * j, (INPUT + j * 69632) / 16 - 1)
        }
        fence()
    }
    if id == 3 {
        math_setup();
        post(102, w + 1)
    }
    if id == 4 {
        wait(102, w + 1)
    }
    let start = tick();
    for (mi, p) in MOD.into_iter().enumerate() {
        let len = ((1 << 24) - 256) / (1024 * (p / 2) * if p > 65 { p - 33 } else { p / 2 });
        let depth = k + if mi == 0 { k.div_ceil(8) } else { 0 };
        let mut section = 0;
        while section < depth {
            if id != 4 && step != 0 {
                wait(14, epoch + step)
            }
            if id == 2 {
                tile_setup()
            } else if id == 4 {
                pack_setup()
            }
            for part in section..depth.min(section + len) {
                if id == 2 {
                    let t = tick();
                    wait(12, epoch + step + 1);
                    wait(13, epoch + step + 1);
                    stall += tick() - t;
                    for r in 0..BM {
                        for c in 0..2 {
                            queue(idx(0, step, r), idx(1, step, c))
                        }
                        if TALL && r == 1 {
                            sync();
                            post(100, epoch + step + 1)
                        }
                    }
                    sync();
                    post(15, epoch + step + 1)
                } else if id == 3 {
                    for t in 0..NT {
                        multiply(t & 1)
                    }
                } else {
                    for tile in 0..NT {
                        issue!(0xa6010005, 0xa5000004);
                        sync();
                        let t = tick();
                        cfg(71, ((part != 0) as u32) << 19);
                        cfg(40, (part != 0) as u32);
                        let dst = ACC + tile * 16384;
                        if tile & 1 == 0 {
                            pack::<0, 256>(dst)
                        } else {
                            pack::<256, 256>(dst)
                        }
                        sync();
                        packing += tick() - t;
                        issue!(0xa4000008)
                    }
                }
                step += 1
            }
            section += len;
            if id == 4 {
                wait(15, epoch + step);
                let t = tick();
                if section >= depth {
                    reduce::<true>(mi)
                } else {
                    reduce::<false>(mi)
                }
                reduction += tick() - t;
                post(14, epoch + step)
            }
        }
    }
    match id {
        2 => {
            add(34, tick() - start);
            add(35, stall);
            post(20, w + 1)
        }
        3 => {
            sync();
            post(16, (epoch + step) * NT);
            post(21, w + 1)
        }
        _ => {
            post(17, (epoch + step) * NT);
            add(36, tick() - start);
            add(37, packing);
            add(49, reduction)
        }
    }
}
