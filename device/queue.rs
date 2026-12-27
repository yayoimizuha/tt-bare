// Compiled twice, for the x86 host and the RV64 controller. One timeline
// semaphore per queue is stored at DONE in the consumer's L1. Only completed
// sequence numbers can be used by subsequent jobs.
pub const QUEUES: usize = 32;
pub const MAX_OPS: usize = 1024;
pub const HEAD: u32 = 0xb100;
pub const DONE: u32 = 0xb104;
pub const INPUT: u32 = 0xc000;
pub const OUTPUT: u32 = 0xd000;
pub const LITERAL: u32 = u32::MAX;
pub const SUBMIT: u32 = 0;
pub const FIXED: u32 = 1;
pub const BITS: u32 = 2;
pub const WAIT: u32 = 3;
pub const REPEAT: u32 = 4;
// kind, queue, source, literal, limit, target, mask, first, last, converged
pub type Op = [u32; 10];
pub trait Port {
    fn read(&mut self, q: usize, addr: u32) -> Result<u32, u32>;
    fn write(&mut self, q: usize, addr: u32, v: u32) -> Result<(), u32>;
    fn fence(&mut self);
    fn expired(&self) -> bool;
}

fn wait(bus: &mut impl Port, q: usize, goal: u32, issued: u32) -> Result<(), u32> {
    if goal == 0 || goal > issued {
        return Err(1);
    }
    loop {
        let ack = bus.read(q, DONE)?;
        if ack > issued {
            return Err(2 + ((q as u32) << 8));
        }
        if ack >= goal {
            bus.fence();
            return Ok(());
        }
        if bus.expired() {
            return Err(3 + ((q as u32) << 8));
        }
    }
}
fn result(bus: &mut impl Port, q: usize, seq: u32, issued: u32) -> Result<u32, u32> {
    wait(bus, q, seq, issued)?;
    let addr = OUTPUT + 8 * (seq - 1);
    if bus.read(q, addr)? != seq {
        return Err(4 + ((q as u32) << 8));
    }
    bus.read(q, addr + 4)
}
pub fn execute(bus: &mut impl Port, queues: usize, program: &mut [Op]) -> Result<(), u32> {
    if !(1..=QUEUES).contains(&queues) || !(1..=MAX_OPS).contains(&program.len()) {
        return Err(5);
    }
    let mut issued = [0u32; QUEUES];
    for i in 0..program.len() {
        let [
            kind,
            q,
            source,
            literal,
            limit,
            target,
            mask,
            first,
            last,
            done,
        ] = program[i];
        let q = q as usize;
        if kind > REPEAT || q >= queues || first | last | done != 0 {
            return Err(6);
        }
        let mut input = if source == LITERAL {
            if kind == WAIT {
                return Err(7);
            }
            literal
        } else {
            let j = source as usize;
            if j >= i || program[j][0] == WAIT {
                return Err(8);
            }
            let src = program[j][1] as usize;
            let seq = program[j][8];
            if kind == WAIT {
                wait(bus, src, seq, issued[src])?;
                continue;
            }
            result(bus, src, seq, issued[src])?
        };
        if limit == 0 || limit > 1024 - issued[q] || (kind == SUBMIT && limit != 1) {
            return Err(9);
        }
        let start = issued[q] + 1;
        let mut converged = false;
        for step in 0..limit {
            if bus.expired() {
                return Err(3 + ((q as u32) << 8));
            }
            let seq = issued[q] + 1;
            bus.write(q, INPUT + 4 * (seq - 1), input)?;
            bus.fence();
            bus.write(q, HEAD, seq)?;
            bus.fence();
            issued[q] = seq;
            if kind == SUBMIT || kind == REPEAT && step + 1 == limit {
                break;
            }
            let next = result(bus, q, seq, seq)?;
            if kind == REPEAT {
                input=next;
                continue;
            }
            if if kind == FIXED {
                next == input
            } else {
                (next & mask) == target
            } {
                converged = true;
                break;
            }
            input = next;
        }
        program[i][7] = start;
        program[i][8] = issued[q];
        program[i][9] = u32::from(converged);
    }
    for (q, &goal) in issued[..queues].iter().enumerate() {
        if goal != 0 {
            wait(bus, q, goal, goal)?;
        }
    }
    Ok(())
}
