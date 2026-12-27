    .section .text.exact_round,"axG",@progbits,exact_round,comdat
    .align 2
    .weak exact_round
    .type exact_round, @function
exact_round:
    addi sp,sp,-528
    addi a3,a0,528
    mv a7,sp
    mv t1,sp
    mv a1,sp
    li a0,0
    li a2,0
.Lexact_round_0:
    lw a4,-528(a3)
    lw a5,0(a3)
    addi a1,a1,4
    sub a5,a4,a5
    add a6,a5,a0
    sgtu a4,a5,a4
    sub a2,a2,a4
    sltu a5,a6,a5
    add a0,a5,a2
    sw a6,-4(a1)
    addi a5,sp,528
    addi a3,a3,4
    srai a2,a0,31
    bne a1,a5,.Lexact_round_0
    li a0,0
    li a1,0
    blt a2,zero,.Lexact_round_1
.Lexact_round_2:
    lw a5,524(a7)
    li a4,132
    bne a5,zero,.Lexact_round_3
    lw a5,520(a7)
    li a4,131
    bne a5,zero,.Lexact_round_3
    lw a5,516(a7)
    li a4,130
    bne a5,zero,.Lexact_round_3
    lw a5,512(a7)
    li a4,129
    bne a5,zero,.Lexact_round_3
    li a4,128
    addi a3,a7,508
.Lexact_round_4:
    lw a5,0(a3)
    bne a5,zero,.Lexact_round_3
    lw a5,-4(a3)
    addi a4,a4,-1
    mv a2,a4
    bne a5,zero,.Lexact_round_3
    lw a5,-8(a3)
    addi a4,a4,-1
    bne a5,zero,.Lexact_round_3
    lw a5,-12(a3)
    addi a4,a2,-2
    bne a5,zero,.Lexact_round_3
    lw a5,-16(a3)
    addi a4,a2,-3
    bne a5,zero,.Lexact_round_3
    lw a5,-20(a3)
    addi a4,a2,-4
    bne a5,zero,.Lexact_round_3
    lw a5,-24(a3)
    addi a4,a2,-5
    bne a5,zero,.Lexact_round_3
    lw a5,-28(a3)
    addi a4,a2,-6
    bne a5,zero,.Lexact_round_3
    addi a4,a2,-7
    addi a3,a3,-32
    bne a4,zero,.Lexact_round_4
.Lexact_round_5:
    addi sp,sp,528
    jr ra
.Lexact_round_3:
    slli a4,a4,5
    clz a5,a5
    sub a5,a4,a5
    addi a5,a5,-2048
    li a4,-1022
    addi a5,a5,-101
    max a5,a5,a4
    addi a4,a5,2047
    addi a4,a4,48
    srli a2,a4,5
    sh2add a3,a2,a7
    lw a3,4(a3)
    sh2add t3,a2,a7
    andi a4,a4,31
    lw t5,0(t3)
    li a6,31
    slli t3,a3,1
    sub a6,a6,a4
    sll t3,t3,a6
    srl a6,t5,a4
    srl a3,a3,a4
    add a6,t3,a6
    beq a4,zero,.Lexact_round_6
    addi t3,a2,2
    li t4,132
    beq t3,t4,.Lexact_round_6
    li t6,64
    sh2add t4,t3,a7
    sub t6,t6,a4
    addi t3,t6,-32
    lw t4,0(t4)
    blt t3,zero,.Lexact_round_7
    sll t3,t4,t3
    li t4,0
.Lexact_round_8:
    or a6,a6,t4
    or a3,a3,t3
.Lexact_round_6:
    slli t4,a3,31
    srli t3,a6,1
    andi a6,a6,1
    srli a3,a3,1
    add t3,t4,t3
    beq a6,zero,.Lexact_round_9
    andi a6,t3,1
    beq a6,zero,.Lexact_round_10
.Lexact_round_11:
    addi a4,t3,1
    sltu t3,a4,t3
    add a3,t3,a3
    mv t3,a4
.Lexact_round_9:
    li a4,2097152
    bltu a3,a4,.Lexact_round_12
    slli a4,a3,31
    srli t3,t3,1
    addi a5,a5,-51
    add t3,a4,t3
    srli a3,a3,1
.Lexact_round_13:
    li a4,971
    bgt a5,a4,.Lexact_round_14
    slli a4,a3,12
    srli a4,a4,12
    addi a5,a5,1075
    or a4,a4,a1
    slli a5,a5,20
    or a1,a5,a4
    mv a0,t3
    addi sp,sp,528
    jr ra
.Lexact_round_1:
    mv a4,a7
    li a3,1
.Lexact_round_15:
    lw a2,0(a4)
    addi a5,a3,-1
    sub a5,a5,a2
    sw a5,0(a4)
    seqz a5,a5
    and a3,a5,a3
    addi a4,a4,4
    addi a5,sp,528
    bne a5,a4,.Lexact_round_15
    li a0,0
    li a1,-2147483648
    j .Lexact_round_2
.Lexact_round_12:
    li a4,1048576
    addi a5,a5,-52
    bgeu a3,a4,.Lexact_round_13
    mv a0,t3
    or a1,a1,a3
    j .Lexact_round_5
.Lexact_round_14:
    li a5,2146435072
    or a1,a1,a5
    addi sp,sp,528
    jr ra
.Lexact_round_7:
    li t0,31
    srli t3,t4,1
    sub t0,t0,t6
    sll t4,t4,t6
    srl t3,t3,t0
    j .Lexact_round_8
.Lexact_round_10:
    sh2add a2,a2,a7
.Lexact_round_16:
    lw a6,0(t1)
    addi t1,t1,4
    bne a6,zero,.Lexact_round_11
    bne a2,t1,.Lexact_round_16
    li a2,-1
    sll a4,a2,a4
    andn a4,t5,a4
    beq a4,zero,.Lexact_round_9
    j .Lexact_round_11
    .size exact_round, .-exact_round
