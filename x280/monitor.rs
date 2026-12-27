// Resident RV64 monitor. One producer per hart.
#![no_std]
#![no_main]
use core::arch::asm;
const IDLE: u64 = 1;
const READY: u64 = 2;
const RUNNING: u64 = 3;
const DONE: u64 = 4;
const FAULT: u64 = 5;
const ABI: u64 = 0x54544202;
const IMAGE: usize = 0x08008000;
const END: usize = 0x08010000;

#[repr(C, align(64))]
struct Mailbox {
    state: u64,
    version: u64,
    generation: u64,
    sequence: u64,
    entry: usize,
    argument: u64,
    result: u64,
    completed: u64,
}
const _: () = assert!(core::mem::size_of::<Mailbox>() == 64);
type Job = extern "C" fn(u64) -> u64;
fn fence() {
    unsafe {
        asm!("fence iorw,iorw", options(nostack));
    }
}
// Host writes all fields, drains posted writes, then publishes READY. The
// monitor owns the mailbox through DONE. Only trusted code can be dispatched.
unsafe fn poll(
    p: *mut Mailbox,
    generation: u64,
    previous: &mut u64,
    resolve: impl FnOnce(usize) -> Option<Job>,
) {
    unsafe {
        if (&raw const (*p).state).read_volatile() != READY {
            return;
        }
        fence();
        let data = p.read_volatile();
        let job = if data.version == ABI
            && data.generation == generation
            && data.sequence != 0
            && previous.checked_add(1) == Some(data.sequence)
            && (IMAGE..END).contains(&data.entry)
            && data.entry.is_multiple_of(4)
        {
            resolve(data.entry)
        } else {
            None
        };
        let Some(job) = job else {
            (&raw mut (*p).state).write_volatile(FAULT);
            return;
        };
        (&raw mut (*p).state).write_volatile(RUNNING);
        fence();
        asm!(
            "fence.i",
            "csrw fcsr,zero",
            "csrw vstart,zero",
            options(nostack)
        );
        let result = job(data.argument);
        fence();
        (&raw mut (*p).result).write_volatile(result);
        *previous = data.sequence;
        (&raw mut (*p).completed).write_volatile(data.sequence);
        fence();
        (&raw mut (*p).state).write_volatile(DONE);
    }
}
#[cfg(not(mock))]
core::arch::global_asm!(
    r#"
.section .text.start,"ax"
.option norelax
.global _start
_start:
    .option push
    .option norvc
    j normal
    j rnmi
    j rnmi_error
    .option pop
normal:
    csrw mie,zero
    csrci mstatus,8
    la t0,trap
    csrw mtvec,t0
    csrw 0x7c1,zero
    csrr a0,mhartid
    andi a0,a0,3
    li sp,0x08003000
    slli t0,a0,12
    add sp,sp,t0
    li t0,0x6600
    csrs mstatus,t0
    csrw fcsr,zero
    csrw vstart,zero
    tail monitor

.balign 4
trap:
    csrr t1, mcause
    csrr t2, mepc
    csrr t3, mtval
    li t4,5
    j record
rnmi_error:
    li t4,8
    j read_rnmi
rnmi:
    li t4,6
read_rnmi:
    csrr t1,0x352
    csrr t2,0x351
    li t3,0
record:
    csrr t0,mhartid
    andi t0,t0,3
    slli t0,t0,6
    li t5,0x08001000
    add t0,t0,t5
    sd t1,512(t0)
    sd t2,520(t0)
    sd t3,528(t0)
    fence iorw,iorw
    sd t4,0(t0)
    li t5,6
    bne t4,t5,park
    // Host clears level-triggered RNMI and installs a new generation
    // before publishing state 7. Never return to the interrupted job.
    li t5,7
wait_resume:
    ld t1,0(t0)
    bne t1,t5,wait_resume
    fence iorw,iorw
    fence.i
    csrsi 0x353,8
    j normal
park:
    wfi
    j park
"#
);
#[cfg(not(mock))]
#[unsafe(no_mangle)]
extern "C" fn monitor(id: usize) -> ! {
    let p = (0x08001000 + 64 * id) as *mut Mailbox;
    unsafe {
        // Boot loader initializes all four slots with a nonzero generation.
        let generation = (&raw const (*p).generation).read_volatile();
        if generation == 0 {
            halt()
        }
        (&raw mut (*p).version).write_volatile(ABI);
        (&raw mut (*p).completed).write_volatile(0);
        fence();
        (&raw mut (*p).state).write_volatile(IDLE);
        let mut last = 0;
        let sleep = (0x08001100 as *const u32).read_volatile() == 1;
        let msip = (0x02000000 + 4 * id) as *mut u32;
        if sleep {
            // Local MSIE wakes WFI, global MIE stays disabled.
            asm!("csrsi mie,8", options(nostack));
        }
        loop {
            if sleep {
                msip.write_volatile(0);
                fence();
                // Recheck after clearing the level. A later publication will
                // set MSIP again, including in the check-to-WFI interval.
                if (&raw const (*p).state).read_volatile() != READY {
                    asm!("wfi", options(nostack));
                    continue;
                }
            }
            poll(p, generation, &mut last, |addr| {
                Some(core::mem::transmute::<usize, Job>(addr))
            });
        }
    }
}

#[cfg(mock)]
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    extern "C" fn inc(x: u64) -> u64 {
        x + 1
    }
    extern "C" fn twice(x: u64) -> u64 {
        x * 2
    }
    fn resolve(entry: usize) -> Option<Job> {
        match entry {
            IMAGE => Some(inc),
            _ => Some(twice),
        }
    }
    let mut box0 = Mailbox {
        state: IDLE,
        version: ABI,
        generation: 7,
        sequence: 0,
        entry: IMAGE,
        argument: 0,
        result: 0,
        completed: 0,
    };
    let mut last = 0;
    for n in 1..=1000 {
        box0.sequence = n;
        box0.entry = IMAGE + 4 * (n as usize % 2);
        box0.argument = n;
        box0.state = READY;
        unsafe { poll(&raw mut box0, 7, &mut last, resolve) };
        assert!(
            box0.state == DONE
                && box0.completed == n
                && box0.result == if n % 2 == 0 { n + 1 } else { 2 * n }
        );
        // Disconnect after completion, then inspect the same record again.
        unsafe { poll(&raw mut box0, 7, &mut last, resolve) };
        assert!(last == n && box0.completed == n);
        box0.state = IDLE;
    }
    for (seq, generation, entry) in [
        (1000, 7, IMAGE),
        (1002, 7, IMAGE),
        (1001, 6, IMAGE),
        (1001, 7, END),
        (1001, 7, IMAGE + 1),
    ] {
        box0.state = READY;
        box0.sequence = seq;
        box0.generation = generation;
        box0.entry = entry;
        unsafe { poll(&raw mut box0, 7, &mut last, resolve) };
        assert!(box0.state == FAULT && last == 1000);
    }
    exit(0)
}
#[cfg(mock)]
fn exit(status: u64) -> ! {
    unsafe { asm!("ecall",in("a7")93,in("a0")status,options(noreturn)) }
}
fn halt() -> ! {
    #[cfg(mock)]
    exit(1);
    #[cfg(not(mock))]
    loop {
        core::hint::spin_loop()
    }
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    halt()
}
