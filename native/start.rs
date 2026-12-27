//! Linux x86-64 process entry and allocation for the standalone executable.
//! Rust library consumers supply their own allocator and process startup.
use core::{
    alloc::{GlobalAlloc, Layout},
    arch::{asm, global_asm},
    ptr::null_mut,
};
use rustix::mm::{MapFlags, ProtFlags, mmap_anonymous, munmap};

global_asm!(
    r#"
.global _start
_start:
    xor ebp,ebp
    mov rdi,rsp
    and rsp,-16
    call cli_entry
    ud2
# liballoc has unwind references even with panic=abort. Unwinding is unsupported.
.global rust_eh_personality
.global _Unwind_Resume
rust_eh_personality:
_Unwind_Resume:
    ud2
.global strlen
strlen:
    xor eax,eax
    mov rcx,-1
    repne scasb
    not rcx
    lea rax,[rcx-1]
    ret
.global memcpy
memcpy:
    mov rax,rdi
    mov rcx,rdx
    rep movsb
    ret
.global memmove
memmove:
    cmp rdi,rsi
    jbe memcpy
    mov rax,rdi
    mov rcx,rdx
    lea rdi,[rdi+rdx-1]
    lea rsi,[rsi+rdx-1]
    std
    rep movsb
    cld
    ret
.global memset
memset:
    mov r8,rdi
    mov eax,esi
    mov rcx,rdx
    rep stosb
    mov rax,r8
    ret
.global bcmp
.global memcmp
bcmp:
memcmp:
    xor eax,eax
    mov rcx,rdx
    repe cmpsb
    je 2f
    movzx eax,byte ptr [rdi-1]
    movzx ecx,byte ptr [rsi-1]
    sub eax,ecx
2:
    ret
"#
);

struct Pages;
#[global_allocator]
static HEAP: Pages = Pages;
unsafe impl GlobalAlloc for Pages {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.align() > 4096 {
            return null_mut();
        }
        unsafe {
            mmap_anonymous(
                null_mut(),
                l.size(),
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::PRIVATE,
            )
        }
        .unwrap_or(null_mut())
        .cast()
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        unsafe { self.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let _ = unsafe { munmap(p.cast(), l.size()) };
    }
}

pub fn exit(status: usize) -> ! {
    unsafe { asm!("syscall",in("rax") 231usize,in("rdi") status,options(noreturn)) }
}
pub fn log(fd: usize, msg: &str) {
    let mut rest = msg.as_bytes();
    while !rest.is_empty() {
        let n: isize;
        unsafe {
            asm!("syscall",inlateout("rax") 1usize=>n,in("rdi")fd,in("rsi")rest.as_ptr(),in("rdx")rest.len(),lateout("rcx") _,lateout("r11") _)
        }
        if n <= 0 {
            break;
        }
        rest = &rest[n as usize..];
    }
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    log(2, "tt-bare: internal failure\n");
    exit(101)
}
