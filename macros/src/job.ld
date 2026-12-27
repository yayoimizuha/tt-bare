ENTRY(_start)
SECTIONS {
    . = 0x08008000;
    .text : { KEEP(*(.text.start)) *(.text*) }
    .rodata : { *(.rodata*) *(.srodata*) }
    .data : { *(.data*) *(.sdata*) }
    .bss : { *(.bss*) *(.sbss*) *(COMMON) }
    ASSERT(SIZEOF(.bss) == 0, "X280 job has uninitialized globals")
    ASSERT(. <= 0x08010000, "X280 job overlaps shared data")
    /DISCARD/ : { *(.eh_frame*) }
}
