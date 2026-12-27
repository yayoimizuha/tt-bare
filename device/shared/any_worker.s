    .section .text.any_worker,"ax",@progbits
    .align 2
    .type any_worker, @function
any_worker:
    li a5,45056
    lw t3,16(a5)
    addi sp,sp,-16
    lw t1,20(a5)
    andi a4,a0,1
    addi a5,a2,184
    sh1add a2,a5,a4
    addi t4,t3,2
    addi a5,a0,1
    sw s0,12(sp)
    sh2add a5,a5,a1
    sw s1,8(sp)
    li a4,6
    slli a7,a2,7
    slli t4,t4,6
    addi a6,t1,3
    bgtu t1,a4,.Lany_worker_0
    addi a6,t1,1
.Lany_worker_0:
    li a4,-5111808
    sh2add a0,t1,a7
    lw t5,516(a4)
    andi a2,a5,-4
    sw a5,0(a0)
    or a6,t4,a6
    li a3,0
    li s1,6
    li a5,-5107712
    li s0,18
    li t2,4
    li t0,1
    li t6,12
.Lany_worker_1:
    mv a1,a3
    addi a3,a3,1
    beq t1,a1,.Lany_worker_2
    mv a4,a3
    bleu a1,s1,.Lany_worker_3
    addi a4,a1,3
.Lany_worker_3:
    sw a0,-2048(a5)
    sw zero,-2044(a5)
    sw a6,-2040(a5)
    sw a0,-2036(a5)
    sw zero,-2032(a5)
    or a4,t4,a4
    sw a4,-2028(a5)
    sw s0,-2020(a5)
    sw t2,-2016(a5)
    fence rw, rw
    sw t0,-1984(a5)
.Lany_worker_4:
    lw a4,-1984(a5)
    bne a4,zero,.Lany_worker_4
.Lany_worker_2:
    bne a3,t6,.Lany_worker_1
    li a3,-5111808
    li a4,10
.Lany_worker_5:
    lw a5,516(a3)
    sub a5,a5,t5
    bleu a5,a4,.Lany_worker_5
    fence rw, rw
    li a3,0
    addi a1,a7,48
    mv a4,a7
.Lany_worker_6:
    lw a5,0(a4)
    bgtu a2,a5,.Lany_worker_6
    addi a4,a4,4
    or a3,a3,a5
    bne a1,a4,.Lany_worker_6
    fence rw, rw
    li a5,-5046272
    sh2add a0,t3,a7
    lw t4,516(a5)
    sw a3,64(a0)
    sltiu a5,t1,7
    addi a0,a0,64
    andi a3,a3,-4
    addi t5,t1,3
    beq a5,zero,.Lany_worker_7
    addi t5,t1,1
.Lany_worker_7:
    li a1,128
    li a2,0
    li a5,-5042176
    li t2,18
    li t0,4
    li t6,1
    li t1,10
.Lany_worker_8:
    beq t3,a2,.Lany_worker_9
    sw a0,-2048(a5)
    sw zero,-2044(a5)
    sw a6,-2040(a5)
    sw a0,-2036(a5)
    sw zero,-2032(a5)
    or a4,t5,a1
    sw a4,-2028(a5)
    sw t2,-2020(a5)
    sw t0,-2016(a5)
    fence rw, rw
    sw t6,-1984(a5)
.Lany_worker_10:
    lw a4,-1984(a5)
    bne a4,zero,.Lany_worker_10
.Lany_worker_9:
    addi a2,a2,1
    addi a1,a1,64
    bne a2,t1,.Lany_worker_8
    li a2,-5046272
    li a4,8
.Lany_worker_11:
    lw a5,516(a2)
    sub a5,a5,t4
    bleu a5,a4,.Lany_worker_11
    fence rw, rw
    li a0,0
    addi a4,a7,64
    addi a2,a7,104
.Lany_worker_12:
    lw a5,0(a4)
    bgtu a3,a5,.Lany_worker_12
    addi a4,a4,4
    or a0,a0,a5
    bne a2,a4,.Lany_worker_12
    fence rw, rw
    lw s0,12(sp)
    lw s1,8(sp)
    andi a0,a0,3
    addi sp,sp,16
    jr ra
    .size any_worker, .-any_worker
