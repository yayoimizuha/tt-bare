const CARRY: u32 = 0x150000;
const fn mag(x: i32) -> u32 {
    if x < 0 { (128 - x) as u32 } else { x as u32 }
}
const SHIFT97: ([u16; 193], [u8; 105]) = {
    let mut a = [0; 193];
    let mut b = [0; 105];
    let mut i = 0;
    while i <= 192 {
        let v = if i >= 128 { 225 - i } else { i };
        let mut t = v << 8;
        let mut d = 1;
        while d <= 8 {
            if v + d == 33 || v + d == 64 {
                t |= 1 << (d - 1)
            }
            d += 1
        }
        a[i] = t as u16;
        i += 1
    }
    i = 0;
    while i < 105 {
        let mut x = i as i32;
        if x >= 49 {
            x -= 97
        }
        if x & 1 != 0 && x.abs() > 31 {
            x += if x < 0 { 97 } else { -97 }
        }
        b[i] = mag(x) as u8;
        i += 1
    }
    (a, b)
};
fn column97(p: u32) -> u32 {
    let mut mask = 0u32;
    let mut values = [0; 8];
    for (k, v) in values.iter_mut().enumerate() {
        let x = unsafe { ((p + k as u32 * 16) as *const u8).read_volatile() };
        let t = SHIFT97.0[x as usize] as u32;
        *v = t >> 8;
        mask |= t
    }
    let d = 1 + mask.trailing_ones();
    for (k, v) in values.into_iter().enumerate() {
        unsafe { ((p + k as u32 * 16) as *mut u8).write_volatile(SHIFT97.1[(v + d) as usize]) }
    }
    128 + d
}
fn sum97(p: u32) -> u32 {
    let a = get(p);
    let b = get(p + 4);
    let u = a >> 7 & 0x01010101;
    let v = b >> 7 & 0x01010101;
    let z = (a ^ (u * 255)) + (b ^ (v * 255));
    let h = (z & 0xff00ff) + (z >> 8 & 0xff00ff);
    let s = ((h & 65535) + (h >> 16)) as i32 - 127 * (((u + v) * 0x01010101) >> 24) as i32;
    mag((s + 436) % 97 - 48)
}
#[unsafe(link_section = ".init.lift")]
#[inline(never)]
fn fix97(b: u32, src: u32, id: u32) {
    let dst = CARRY + id / 2 * 8192;
    let src = src + id / 2 * 8192;
    let start = id % 2 * 32;
    for g in 0..16 {
        if b == 0 {
            for row in start..start + 32 {
                let x = sum97(src + g / 2 * 1024 + row * 16 + g % 2 * 8);
                unsafe { ((dst + row * 16 + g) as *mut u8).write_volatile(x as u8) }
            }
        } else {
            for c in (start..start + 32).step_by(4) {
                let p = src + g / 2 * 1024 + c / 16 * 256 + g % 2 * 128 + c % 16;
                let mut used = 0;
                for j in 0..8 {
                    used |= get(p + 16 * j)
                }
                used &= 0x40404040;
                let mut patch = 0;
                while used != 0 {
                    let k = used.trailing_zeros() / 8;
                    patch |= column97(p + k) << (8 * k);
                    used &= used - 1
                }
                put(dst + c / 16 * 256 + g * 16 + c % 16, patch)
            }
        }
    }
}
