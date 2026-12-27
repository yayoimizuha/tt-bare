ENTRY(brisc_entry)
SECTIONS {
    . = 0;
    .entry : { KEEP(*(.text.entries)) }
    .text : { *(.text*) }
    .rodata : { *(.rodata*) *(.srodata*) }
    /* Changing a generated function's size need not move the common
       entry, ticket checks, DMA completion or panic constants. */
    .user : ALIGN(64) { *(.ttbare_tag) *(.ttbare_user) }
    .data : { *(.data*) *(.sdata*) }
    ASSERT(!DEFINED(ttbare_readonly) || SIZEOF(.data) == 0, "retained image contains writable data")
    .bss : { *(.bss*) *(.sbss*) *(COMMON) }
    ASSERT(SIZEOF(.bss) == 0, "static mutable storage needs explicit initialization")
    .end : { BYTE(0); . = ALIGN(4); KEEP(*(.ttbare_end)) }
    ASSERT(. <= 0xb000, "device program overlaps the launch mailbox")
    /DISCARD/ : { *(.eh_frame*) }
}
