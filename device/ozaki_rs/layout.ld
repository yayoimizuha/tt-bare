ENTRY(brisc_entry)
SECTIONS {
    . = 0;
    .entry : { KEEP(*(.start0)) . = 0x100; KEEP(*(.start1)) . = 0x200; KEEP(*(.start2)) . = 0x300; KEEP(*(.start3)) . = 0x400; KEEP(*(.start4)) }
    . = 0x1000;
    .text : { *(.text*) }
    .rodata : { *(.rodata*) *(.srodata*) }
    /DISCARD/ : { *(.eh_frame*) }
    .data : { *(.data*) *(.sdata*) }
    .bss (NOLOAD) : { *(.bss*) *(COMMON) }
    ASSERT(. <= 0xb000, "resident code overlaps control")
    /* 0xb000 is the mailbox and 0xc000 holds scales during GEMM.
       All harts return to resident code before the local overlay
       barrier. The stream then reuses this space for its first tiles. */
    .encoder 0xd000 : { *(.init*) *(.encoder*) }
    ASSERT(. <= 0x19000, "encoder overlaps scale scratch")
}
