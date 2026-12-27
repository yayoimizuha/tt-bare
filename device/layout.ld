ENTRY(brisc_entry)
SECTIONS {
    . = 0;
    .entry : { *(.text.entries) }
    . = 0x1000;
    .text : { *(.text*) }
    .rodata : { *(.rodata*) *(.srodata*) }
    .data : { *(.data*) *(.sdata*) }
    .bss (NOLOAD) : { *(.bss*) *(COMMON) }
    ASSERT(. <= 0xb000, "resident code overlaps control")
    /* 0xb000 is the mailbox and 0xc000 holds scales during GEMM.
       All harts have finished these helpers before the global archive
       barrier. The stream then reuses this space for its first tiles. */
    .encoder 0xd000 : { *(.encoder*) }
    ASSERT(. <= 0x19000, "encoder overlaps scale scratch")
}
