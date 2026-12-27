//! Explicit negative test. Leaves card 0 quarantined until a warm reset.
use std::time::{Duration, Instant};
use tt_bare::{Device, Error, Memory, Result, X280Target, X280Window};

#[tt_bare::x280]
fn writer(addr: u64) -> u64 {
    let p = addr as *mut u32;
    let mut sequence = 1;
    loop {
        unsafe {
            for i in 1..4096 {
                p.add(i).write_volatile(sequence);
            }
            core::arch::asm!("fence iorw,iorw", options(nostack));
            p.write_volatile(sequence);
            core::arch::asm!("fence iorw,iorw", options(nostack));
        }
        sequence = sequence.wrapping_add(1);
    }
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let mem = Memory::Gddr(0);
    let addr = 0x26000000;
    unsafe {
        d.write_memory(mem, addr, &[0; 16384])?;
    }
    let mut x = d.attach_x280()?;
    let p = unsafe { x.map_window(0, X280Window::Small(20), X280Target::Gddr(0), addr as u64)? };
    let t = unsafe { x.submit(0, writer(), p)? };
    let error = x.wait(t, Duration::from_millis(17)).unwrap_err();
    println!("expected {error}");
    let start = Instant::now();
    let interrupt = unsafe { x.recover(0, false) }.unwrap_err();
    println!("RNMI elapsed {:?}, {interrupt}", start.elapsed());
    let mut before = [0u8; 16384];
    let mut samples =
        String::from("time_us,committed,old_words,next_words,other_words,changed_bytes\n");
    for wait in [0, 1, 5, 10, 50, 100] {
        std::thread::sleep(Duration::from_millis(wait));
        let mut after = [0u8; 16384];
        unsafe {
            x.inspect_interrupted(0, mem, addr, &mut after)?;
        }
        let current = u32::from_le_bytes(after[..4].try_into().unwrap());
        let mut counts = [0; 3];
        for &v in after[4..].as_chunks::<4>().0 {
            let diff = u32::from_le_bytes(v).wrapping_sub(current);
            counts[diff.min(2) as usize] += 1;
        }
        let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
        samples.push_str(&format!(
            "{},{current},{},{},{},{changed}\n",
            start.elapsed().as_micros(),
            counts[0],
            counts[1],
            counts[2]
        ));
        println!("committed={current}, counts={counts:?} changes={changed}");
        before = after;
    }
    assert!(x.write_data(0, 0, &[0; 4]).is_err());
    drop(x);
    assert!(unsafe { d.write_memory(mem, addr, &[0; 4]) }.is_err());
    if let Some(path) = std::env::args().nth(1) {
        std::fs::write(path, samples).map_err(|e| Error::other(e.to_string()))?;
    }
    println!("quarantined, card reset required");
    Ok(())
}
