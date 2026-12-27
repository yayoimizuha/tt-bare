    .section .text.slow_quantize,"ax",@progbits
    .align 2
    .type slow_quantize, @function
slow_quantize:
    mv a3,a1
    srli a5,a1,20
    li a1,1048576
    addi a4,a1,-1
    andi a5,a5,2047
    mv a6,a0
    and a4,a3,a4
    beq a5,zero,.Lslow_quantize_0
    addi a5,a5,-1075
    add a2,a5,a2
    or a1,a4,a1
    blt a2,zero,.Lslow_quantize_1
.Lslow_quantize_2:
    addi a5,a2,-32
    blt a5,zero,.Lslow_quantize_3
    sll a5,a6,a5
    li a0,0
    mv a1,a5
.Lslow_quantize_4:
    bge a3,zero,.Lslow_quantize_5
    snez a5,a0
    neg a1,a1
    sub a1,a1,a5
    neg a0,a0
.Lslow_quantize_5:
    ret
.Lslow_quantize_0:
    or a5,a0,a4
    mv a1,a4
    beq a5,zero,.Lslow_quantize_5
    li a5,-1074
    add a2,a5,a2
    bge a2,zero,.Lslow_quantize_2
.Lslow_quantize_1:
    li a5,-53
    blt a2,a5,.Lslow_quantize_6
    neg a5,a2
    addi a7,a5,-32
    blt a7,zero,.Lslow_quantize_7
    srl a7,a1,a7
    li t1,0
.Lslow_quantize_8:
    not a2,a2
    addi a5,a2,-32
    blt a5,zero,.Lslow_quantize_9
    li a0,1
    sll a0,a0,a5
    li a5,0
.Lslow_quantize_10:
    slli a2,a5,1
    seqz t3,a2
    srli a4,a5,31
    sh1add a4,a0,a4
    sub a4,a4,t3
    addi a2,a2,-1
    and a4,a4,a1
    and a2,a2,a6
    bgtu a4,a0,.Lslow_quantize_11
    beq a4,a0,.Lslow_quantize_12
.Lslow_quantize_13:
    xor a5,a5,a2
    xor a0,a0,a4
    or a5,a5,a0
    seqz a5,a5
    and a5,a7,a5
.Lslow_quantize_14:
    add a0,a5,a7
    sltu a5,a0,a5
    add a1,a5,t1
    j .Lslow_quantize_4
.Lslow_quantize_6:
    li a0,0
    li a1,0
    j .Lslow_quantize_4
.Lslow_quantize_3:
    li a0,31
    sub a0,a0,a2
    srli a4,a6,1
    sll a5,a1,a2
    srl a4,a4,a0
    add a5,a4,a5
    sll a0,a6,a2
    mv a1,a5
    j .Lslow_quantize_4
.Lslow_quantize_12:
    bleu a2,a5,.Lslow_quantize_13
.Lslow_quantize_11:
    li a5,1
    j .Lslow_quantize_14
.Lslow_quantize_7:
    li a0,31
    sub a0,a0,a5
    slli a4,a1,1
    sll a4,a4,a0
    srl a7,a6,a5
    add a7,a4,a7
    srl t1,a1,a5
    j .Lslow_quantize_8
.Lslow_quantize_9:
    li a5,1
    sll a5,a5,a2
    li a0,0
    j .Lslow_quantize_10
    .size slow_quantize, .-slow_quantize
