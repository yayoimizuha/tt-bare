    .section .text.general_round,"ax",@progbits
    .align 2
    .type general_round, @function
general_round:
    lw a5,12(a0)
    mv a4,a0
    mv t6,a1
    li a0,0
    li a1,0
    blt a5,zero,.Lgeneral_round_0
.Lgeneral_round_1:
    bne a5,zero,.Lgeneral_round_2
    lw a5,8(a4)
    bne a5,zero,.Lgeneral_round_3
    lw a5,4(a4)
    bne a5,zero,.Lgeneral_round_4
    lw a5,0(a4)
    li a3,32
    bne a5,zero,.Lgeneral_round_5
.Lgeneral_round_6:
    ret
.Lgeneral_round_2:
    li a3,128
.Lgeneral_round_5:
    clz a5,a5
    sub a5,a3,a5
    add a5,a5,t6
    li a2,-1022
    addi t4,a5,-1
    max t4,t4,a2
    addi t5,t4,-52
    sub a2,t5,t6
    ble a2,zero,.Lgeneral_round_7
    addi a2,a2,-1
    srli t0,a2,5
    li a5,3
    bgtu t0,a5,.Lgeneral_round_6
    addi a6,t0,1
    sh2add a5,t0,a4
    li a3,4
    lw t2,0(a5)
    andi a7,a2,31
    beq a6,a3,.Lgeneral_round_8
    addi a3,a7,-32
    sh2add a6,a6,a4
    lw a5,0(a6)
    blt a3,zero,.Lgeneral_round_9
    srl a3,a5,a3
    li a2,0
.Lgeneral_round_10:
    beq a7,zero,.Lgeneral_round_11
    addi a5,t0,2
    li a6,4
    beq a5,a6,.Lgeneral_round_12
    li t1,64
    sh2add a5,a5,a4
    sub t1,t1,a7
    addi a6,t1,-32
    lw a5,0(a5)
    blt a6,zero,.Lgeneral_round_13
    sll a6,a5,a6
    li a5,0
.Lgeneral_round_14:
    or a3,a3,a5
    or a2,a2,a6
.Lgeneral_round_11:
    srli t6,a3,1
    slli a6,a2,31
    andi a3,a3,1
    srli a5,a2,1
    add t6,a6,t6
    beq a3,zero,.Lgeneral_round_15
    andi a3,t6,1
    beq a3,zero,.Lgeneral_round_16
.Lgeneral_round_17:
    addi a4,t6,1
    sltu t6,a4,t6
    add a5,t6,a5
    li a3,2097152
    mv t6,a4
    bltu a5,a3,.Lgeneral_round_18
.Lgeneral_round_19:
    slli a4,a5,31
    srli t6,t6,1
    addi t5,t4,-51
    add t6,a4,t6
    srli a5,a5,1
.Lgeneral_round_20:
    li a4,971
    bgt t5,a4,.Lgeneral_round_21
    slli a5,a5,12
    srli a5,a5,12
    addi a4,t5,1075
    or a5,a5,a1
    slli a4,a4,20
    or a1,a4,a5
.Lgeneral_round_22:
    mv a0,t6
    ret
.Lgeneral_round_7:
    sub a3,t6,t5
    addi a5,a3,-32
    lw t6,0(a4)
    lw a6,4(a4)
    blt a5,zero,.Lgeneral_round_23
    sll a5,t6,a5
    li t6,0
.Lgeneral_round_15:
    li a3,2097152
    bgeu a5,a3,.Lgeneral_round_19
.Lgeneral_round_18:
    li a4,1048576
    bgeu a5,a4,.Lgeneral_round_20
.Lgeneral_round_24:
    mv a0,t6
    or a1,a1,a5
    ret
.Lgeneral_round_0:
    lw t3,0(a4)
    lw a2,4(a4)
    lw a6,8(a4)
    snez t4,t3
    neg t1,a2
    sgtu a3,t4,t1
    snez a2,a2
    neg a7,a6
    or a2,a2,a3
    sgtu a3,a2,a7
    snez a6,a6
    or a6,a6,a3
    add a5,a6,a5
    neg t3,t3
    sub t1,t1,t4
    neg a5,a5
    sub a7,a7,a2
    sw t3,0(a4)
    sw t1,4(a4)
    sw a5,12(a4)
    sw a7,8(a4)
    li a1,-2147483648
    j .Lgeneral_round_1
.Lgeneral_round_23:
    li a2,31
    srli a4,t6,1
    sub a2,a2,a3
    sll a5,a6,a3
    srl a4,a4,a2
    sll t6,t6,a3
    add a5,a4,a5
    j .Lgeneral_round_15
.Lgeneral_round_8:
    srl t6,t2,a7
    andi a3,t6,1
    li a5,0
    srli t6,t6,1
    beq a3,zero,.Lgeneral_round_22
    andi a3,t6,1
    beq a3,zero,.Lgeneral_round_25
    addi t6,t6,1
    j .Lgeneral_round_24
.Lgeneral_round_21:
    li a5,2146435072
    or a1,a1,a5
    ret
.Lgeneral_round_9:
    li a3,31
    sub a3,a3,a7
    slli a6,a5,1
    sll a6,a6,a3
    srl a3,t2,a7
    srl a2,a5,a7
    add a3,a6,a3
    j .Lgeneral_round_10
.Lgeneral_round_3:
    li a3,96
    j .Lgeneral_round_5
.Lgeneral_round_13:
    li t3,31
    srli a6,a5,1
    sub t3,t3,t1
    sll a5,a5,t1
    srl a6,a6,t3
    j .Lgeneral_round_14
.Lgeneral_round_4:
    li a3,64
    j .Lgeneral_round_5
.Lgeneral_round_16:
    beq t0,zero,.Lgeneral_round_26
.Lgeneral_round_25:
    mv t1,a4
    li a2,0
.Lgeneral_round_27:
    addi a2,a2,1
    lw t3,0(t1)
    addi a6,a2,-4
    sgtu a3,t0,a2
    snez a6,a6
    bne t3,zero,.Lgeneral_round_17
    and a3,a3,a6
    addi t1,t1,4
    bne a3,zero,.Lgeneral_round_27
.Lgeneral_round_26:
    li a4,-1
    sll a4,a4,a7
    andn a4,t2,a4
    beq a4,zero,.Lgeneral_round_15
    j .Lgeneral_round_17
.Lgeneral_round_12:
    srli t6,a3,1
    slli a6,a2,31
    andi a3,a3,1
    srli a5,a2,1
    add t6,a6,t6
    beq a3,zero,.Lgeneral_round_15
    andi a3,t6,1
    bne a3,zero,.Lgeneral_round_17
    j .Lgeneral_round_25
    .size general_round, .-general_round
