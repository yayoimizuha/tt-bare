# Blackhole embeds the high two opcode bits in the low two bits.
.macro tensix word
    .4byte (((\word) << 2) & 0xffffffff) | (((\word) >> 30) & 3)
.endm
.macro SFPLOAD dst, offset, fmt, mode
    tensix (0x70000000 | (\dst<<20) | (\fmt<<16) | (\mode<<13) | \offset)
.endm
.macro SFPSTORE src, offset, fmt, mode
    tensix (0x72000000 | (\src<<20) | (\fmt<<16) | (\mode<<13) | \offset)
.endm
.macro SFPLOADI dst, value, fmt
    tensix (0x71000000 | (\dst<<20) | (\fmt<<16) | \value)
.endm
.macro SFPMUL24 dst, a, b, mode
    tensix (0x98000900 | (\a<<16) | (\b<<12) | (\dst<<4) | \mode)
.endm
.macro SFPAND dst, a, b, mode
    tensix (0x7e000000 | (\a<<12) | (\b<<8) | (\dst<<4) | \mode)
.endm
.macro SFPOR dst, a, b, mode
    tensix (0x7f000000 | (\a<<12) | (\b<<8) | (\dst<<4) | \mode)
.endm
.macro SFPSHFT dst, src, imm, mode
    tensix (0x7a000000 | ((\imm & 4095)<<12) | (\src<<8) | (\dst<<4) | \mode)
.endm
.macro SFPIADD dst, src, imm, mode
    tensix (0x79000000 | ((\imm & 4095)<<12) | (\src<<8) | (\dst<<4) | \mode)
.endm
.macro TTREPLAY start, length, execute, load
    tensix (0x04000000 | (\start<<14) | (\length<<4) | (\execute<<1) | \load)
.endm
