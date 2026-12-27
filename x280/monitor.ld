ENTRY(_start)
SECTIONS {
    . = 0x08000000;
    .text : { KEEP(*(.text.start)) *(.text*) }
    .rodata : { *(.rodata*) *(.srodata*) }
    .data : { *(.data*) *(.sdata*) }
    .bss : { *(.bss*) *(.sbss*) *(COMMON) }
    ASSERT(SIZEOF(.bss) == 0, "no implicit BSS initialization")
    ASSERT(. <= 0x08000800, "monitor overlaps the LIM ECC marker")
    /DISCARD/ : { *(.eh_frame*) }
}
