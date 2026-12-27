    .section .text.reconstruct,"ax",@progbits
    .align 2
    .globl reconstruct
    .type reconstruct, @function
reconstruct:
    addi sp,sp,-128
    sw s2,112(sp)
    sw s5,100(sp)
    mv s2,a0
    mv s5,a1
    li a0,128
    li a1,0
    sw ra,124(sp)
    sw s0,120(sp)
    sw s1,116(sp)
    sw s3,108(sp)
    sw s4,104(sp)
    sw s6,96(sp)
    sw s7,92(sp)
    sw s8,88(sp)
    sw s9,84(sp)
    sw s10,80(sp)
    sw s11,76(sp)
    sw a2,60(sp)
    call raw_setup
    tensix 0x71020124
    tensix 0x71087900
    tensix 0x91000000
    tensix 0x71020084
    tensix 0x71080b00
    tensix 0x91000040
    tensix 0x91000481
    tensix 0x8f000000
    li a5,45056
    lw s4,12(a5)
    beq s4,zero,.Lreconstruct_0
    lui a5,%hi(weights)
    addi s3,a5,%lo(weights)
    mv s1,s3
    li s0,0
    li s6,-1114112
    j .Lreconstruct_1
.Lreconstruct_2:
    call accumulate_0
    mv a0,s1
    call accumulate_4
    tensix 0xa2960800
    addi s0,s0,1
    add s2,s2,s5
    addi s1,s1,32
    beq s0,s4,.Lreconstruct_3
.Lreconstruct_1:
    srli a5,s2,4
    addi a5,a5,-1
    sw a5,304(s6)
    fence rw, rw
    tensix 0x5120000b
    tensix 0x5420000f
    tensix 0x42000281
    tensix 0xa2900002
    mv a0,s1
    bne s0,zero,.Lreconstruct_2
    call contribute_four_01
    call contribute_four_41
    tensix 0xa2960800
    addi s0,s0,1
    add s2,s2,s5
    addi s1,s1,32
    bne s0,s4,.Lreconstruct_1
.Lreconstruct_3:
    addi a5,s0,-21
    seqz a5,a5
    addi a5,a5,21
    slli a5,a5,5
    li t1,4096
    li a4,21
    add a5,s3,a5
    addi t1,t1,179
    li t5,981
    bne s0,a4,.Lreconstruct_4
.Lreconstruct_5:
    lw a3,20(a5)
    lw a0,0(a5)
    lw t3,4(a5)
    zext.h t6,a3
    lw a6,8(a5)
    zext.h s10,a0
    lw a1,12(a5)
    zext.h s9,t3
    lw a2,16(a5)
    zext.h s1,a6
    lw a4,24(a5)
    zext.h t2,a1
    lw a5,28(a5)
    zext.h t0,a2
    li s2, 1899102208
    zext.h a7,a4
    srli t4,a0,16
    zext.h a0,a5
    add s2,s2,t6
    srli a5,a5,16
    li t6, 1900544000
    add t6,t6,a5
    li a5, 1897005056
    add t5,t5,a5
    li a5, 1897005056
    add a5,t1,a5
    sw a5,4(sp)
    li a5, 1880416256
    sw a5,28(sp)
    li a5, 1882513408
    sw a5,32(sp)
    li a5, 1883561984
    sw a5,36(sp)
    li a5, 1913970688
    sw a5,40(sp)
    li a5, 1882513408
    sw a5,48(sp)
    li a5, 1883561984
    sw a5,56(sp)
    li a5, 1913970688
    sw a5,24(sp)
    li a5, 1882513408
    li s0, 1898053632
    sw a5,44(sp)
    li a5, 1883561984
    add s10,s10,s0
    sw a5,8(sp)
    li s0, 1898446848
    li a5, 1913970688
    add t4,t4,s0
    sw a5,20(sp)
    li s0, 1899102208
    li a5, 1882513408
    srli t3,t3,16
    add s9,s9,s0
    li s8, 1898053632
    li s0, 1899495424
    li s6, 1899102208
    li s4, 1898053632
    sw a5,52(sp)
    li a5, 1882513408
    srli a4,a4,16
    add t3,t3,s0
    srli a6,a6,16
    add s8,s8,s1
    li s7, 1898446848
    srli a1,a1,16
    add s6,s6,t2
    li s5, 1899495424
    srli a2,a2,16
    add s4,s4,t0
    li s3, 1898446848
    srli a3,a3,16
    li s1, 1899495424
    li s0, 1898053632
    li t2, 1898446848
    li t0, 1900150784
    sw a5,12(sp)
    li a5, 1913970688
    add t2,t2,a4
    sw a5,16(sp)
    add s7,s7,a6
    add s5,s5,a1
    add s3,s3,a2
    add s1,s1,a3
    add s0,s0,a7
    add t0,t0,a0
    li s11, 1879367680
    li a4,256
    li a5,-1835008
.Lreconstruct_6:
    add a3,s11,a4
    sw a3, 0(a5)
    SFPSHFT 0, 0, 1, 5
    lw a3,28(sp)
    addi a2,a4,-32
    add a3,a2,a3
    sw a3, 0(a5)
    TTREPLAY 27, 5, 1, 1
    SFPSHFT 1, 1, -15, 5
    SFPIADD 0, 1, 0, 4
    sw t5, 0(a5)
    SFPLOADI 1, 0, 8
    SFPIADD 0, 1, 0, 4
    lw a3,4(sp)
    sw a3, 0(a5)
    SFPLOADI 1, 0, 8
    SFPMUL24 0, 0, 1, 1
    SFPLOADI 1, 62602, 2
    SFPLOADI 1, 65482, 8
    lw a1,32(sp)
    addi a3,a4,-224
    add a1,a3,a1
    sw a1, 0(a5)
    SFPIADD 3, 1, 0, 4
    sw s10, 0(a5)
    sw t4, 0(a5)
    TTREPLAY 9, 5, 1, 1
    SFPMUL24 1, 0, 2, 0
    SFPMUL24 2, 0, 2, 1
    SFPSHFT 2, 2, 23, 5
    SFPOR 1, 1, 2, 1
    SFPIADD 1, 3, 0, 6
    lw a6,36(sp)
    addi a0,a4,-192
    add a1,a0,a6
    sw a1, 0(a5)
    SFPSHFT 2, 1, -16, 7
    SFPIADD 4, 2, 0, 4
    sw s9, 0(a5)
    sw t3, 0(a5)
    TTREPLAY 0, 9, 1, 1
    SFPMUL24 2, 0, 3, 0
    SFPMUL24 3, 0, 3, 1
    SFPSHFT 3, 3, 23, 5
    SFPOR 2, 2, 3, 1
    SFPIADD 2, 4, 0, 6
    SFPLOADI 3, 65535, 2
    SFPAND 1, 1, 3, 1
    SFPSHFT 3, 2, 16, 5
    SFPOR 1, 1, 3, 1
    lw a7,40(sp)
    add a3,a3,a7
    sw a3, 0(a5)
    SFPSHFT 2, 2, -16, 7
    lw a6,48(sp)
    addi a1,a4,-160
    add a3,a6,a1
    sw a3, 0(a5)
    SFPIADD 3, 2, 0, 4
    sw s8, 0(a5)
    sw s7, 0(a5)
    TTREPLAY 9, 5, 0, 0
    lw t1,56(sp)
    addi a3,a4,-128
    add a7,t1,a3
    sw a7, 0(a5)
    SFPSHFT 2, 1, -16, 7
    SFPIADD 4, 2, 0, 4
    sw s6, 0(a5)
    sw s5, 0(a5)
    TTREPLAY 0, 9, 0, 0
    lw a6,24(sp)
    add a0,a0,a6
    sw a0, 0(a5)
    SFPSHFT 2, 2, -16, 7
    lw a6,44(sp)
    addi a0,a4,-96
    add a0,a6,a0
    sw a0, 0(a5)
    SFPIADD 3, 2, 0, 4
    sw s4, 0(a5)
    sw s3, 0(a5)
    TTREPLAY 9, 5, 0, 0
    lw a6,8(sp)
    addi a0,a4,-64
    add a0,a6,a0
    sw a0, 0(a5)
    SFPSHFT 2, 1, -16, 7
    SFPIADD 4, 2, 0, 4
    sw s2, 0(a5)
    sw s1, 0(a5)
    TTREPLAY 0, 9, 0, 0
    lw a0,20(sp)
    add a1,a0,a1
    sw a1, 0(a5)
    SFPSHFT 2, 2, -16, 7
    lw a0,52(sp)
    add a2,a2,a0
    sw a2, 0(a5)
    SFPIADD 3, 2, 0, 4
    sw s0, 0(a5)
    sw t2, 0(a5)
    TTREPLAY 9, 5, 0, 0
    lw a2,12(sp)
    add a6,a2,a4
    sw a6, 0(a5)
    TTREPLAY 14, 13, 1, 1
    SFPSHFT 2, 1, -16, 7
    SFPIADD 3, 2, 0, 4
    sw t0, 0(a5)
    sw t6, 0(a5)
    SFPMUL24 2, 0, 4, 0
    SFPMUL24 0, 0, 4, 1
    SFPSHFT 0, 0, 23, 5
    SFPOR 0, 2, 0, 1
    SFPIADD 0, 3, 0, 6
    SFPLOADI 2, 65535, 2
    SFPAND 1, 1, 2, 1
    SFPSHFT 0, 0, 16, 5
    SFPOR 1, 1, 0, 1
    lw a2,16(sp)
    add a3,a2,a3
    sw a3, 0(a5)
    addi a6,a4,2
    add a3,s11,a6
    sw a3, 0(a5)
    SFPSHFT 0, 0, 1, 5
    lw a3,28(sp)
    addi a2,a4,-30
    add a3,a2,a3
    sw a3, 0(a5)
    TTREPLAY 27, 5, 0, 0
    lw a1,4(sp)
    sw a1, 0(a5)
    SFPLOADI 1, 0, 8
    SFPMUL24 0, 0, 1, 1
    SFPLOADI 1, 62602, 2
    SFPLOADI 1, 65482, 8
    lw a1,32(sp)
    addi a3,a4,-222
    add a1,a3,a1
    sw a1, 0(a5)
    SFPIADD 3, 1, 0, 4
    sw s10, 0(a5)
    sw t4, 0(a5)
    TTREPLAY 9, 5, 0, 0
    lw a1,36(sp)
    addi a0,a4,-190
    add a1,a0,a1
    sw a1, 0(a5)
    SFPSHFT 2, 1, -16, 7
    SFPIADD 4, 2, 0, 4
    sw s9, 0(a5)
    sw t3, 0(a5)
    TTREPLAY 0, 9, 0, 0
    lw a7,40(sp)
    add a3,a3,a7
    sw a3, 0(a5)
    SFPSHFT 2, 2, -16, 7
    lw a3,48(sp)
    addi a1,a4,-158
    add a3,a3,a1
    sw a3, 0(a5)
    SFPIADD 3, 2, 0, 4
    sw s8, 0(a5)
    sw s7, 0(a5)
    TTREPLAY 9, 5, 0, 0
    addi a3,a4,-126
    add a7,t1,a3
    sw a7, 0(a5)
    SFPSHFT 2, 1, -16, 7
    SFPIADD 4, 2, 0, 4
    sw s6, 0(a5)
    sw s5, 0(a5)
    TTREPLAY 0, 9, 0, 0
    lw a7,24(sp)
    add a0,a0,a7
    sw a0, 0(a5)
    SFPSHFT 2, 2, -16, 7
    lw a7,44(sp)
    addi a0,a4,-94
    add a0,a7,a0
    sw a0, 0(a5)
    SFPIADD 3, 2, 0, 4
    sw s4, 0(a5)
    sw s3, 0(a5)
    TTREPLAY 9, 5, 0, 0
    lw a7,8(sp)
    addi a0,a4,-62
    add a0,a7,a0
    sw a0, 0(a5)
    SFPSHFT 2, 1, -16, 7
    SFPIADD 4, 2, 0, 4
    sw s2, 0(a5)
    sw s1, 0(a5)
    TTREPLAY 0, 9, 0, 0
    lw a0,20(sp)
    add a1,a0,a1
    sw a1, 0(a5)
    SFPSHFT 2, 2, -16, 7
    lw a0,52(sp)
    add a2,a2,a0
    sw a2, 0(a5)
    SFPIADD 3, 2, 0, 4
    sw s0, 0(a5)
    sw t2, 0(a5)
    TTREPLAY 9, 5, 0, 0
    lw a2,12(sp)
    add a6,a2,a6
    sw a6, 0(a5)
    TTREPLAY 14, 13, 0, 0
    lw a2,16(sp)
    add a3,a2,a3
    sw a3, 0(a5)
    addi a4,a4,4
    li a3,288
    bne a4,a3,.Lreconstruct_6
    tensix 0xa2960800
    lw a5,60(sp)
    li a4,-1114112
    srli a5,a5,4
    addi a5,a5,-1
    sw a5,276(a4)
    fence rw, rw
    tensix 0x50840020
    tensix 0x41000000
    tensix 0x50840024
    tensix 0x41000000
    tensix 0x50840028
    tensix 0x41000000
    tensix 0x5084002c
    tensix 0x41000000
    tensix 0x50840030
    tensix 0x41000000
    tensix 0x50840034
    tensix 0x41000000
    tensix 0x50840038
    tensix 0x41000000
    tensix 0x5084003c
    tensix 0x41000000
    tensix 0x50840040
    tensix 0x41000000
    tensix 0x50840044
    tensix 0x41000000
    tensix 0x50840048
    tensix 0x41000000
    tensix 0x5084004c
    tensix 0x41000000
    tensix 0x50840050
    tensix 0x41000000
    tensix 0x50840054
    tensix 0x41000000
    tensix 0x50840058
    tensix 0x41000000
    tensix 0x5084005c
    tensix 0x41000000
    tensix 0x50840060
    tensix 0x41000000
    tensix 0x50840064
    tensix 0x41000000
    tensix 0x50840068
    tensix 0x41000000
    tensix 0x5084006c
    tensix 0x41000000
    tensix 0x50840070
    tensix 0x41000000
    tensix 0x50840074
    tensix 0x41000000
    tensix 0x50840078
    tensix 0x41000000
    tensix 0x5084007c
    tensix 0x41000000
    tensix 0x50840080
    tensix 0x41000000
    tensix 0x50840084
    tensix 0x41000000
    tensix 0x50840088
    tensix 0x41000000
    tensix 0x5084008c
    tensix 0x41000000
    tensix 0x50840090
    tensix 0x41000000
    tensix 0x50840094
    tensix 0x41000000
    tensix 0x50840098
    tensix 0x41000000
    tensix 0x5084009c
    tensix 0x41000001
    li a5,-1572864
    addi a5,a5,4
    sw zero, 0(a5)
    lw a4, 0(a5)
    andi a4, a4, 0
    fence rw, rw
    lw ra,124(sp)
    lw s0,120(sp)
    lw s1,116(sp)
    lw s2,112(sp)
    lw s3,108(sp)
    lw s4,104(sp)
    lw s5,100(sp)
    lw s6,96(sp)
    lw s7,92(sp)
    lw s8,88(sp)
    lw s9,84(sp)
    lw s10,80(sp)
    lw s11,76(sp)
    addi sp,sp,128
    jr ra
.Lreconstruct_0:
    lui a5,%hi(weights+672)
    addi a5,a5,%lo(weights+672)
.Lreconstruct_4:
    li t1,45056
    addi t1,t1,1966
    li t5,89
    j .Lreconstruct_5
    .size reconstruct, .-reconstruct
