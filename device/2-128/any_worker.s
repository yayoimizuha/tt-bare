    .section .text.any_worker,"ax",@progbits
    .align 2
    .type any_worker, @function
any_worker:
    li a5,45056
    lw t1,16(a5)
    addi sp,sp,-16
    lw a7,20(a5)
    addi t3,t1,2
    sw s0,12(sp)
    li a4,6
    addi a5,a0,4
    slli t3,t3,6
    addi a6,a7,3
    bgtu a7,a4,.Lany_worker_0
    addi a6,a7,1
.Lany_worker_0:
    li a0,49152
    addi a0,a0,-1536
    li a4,-5111808
    sh2add a0,a7,a0
    lw t4,516(a4)
    andi a2,a5,-4
    sw a5,0(a0)
    or a6,t3,a6
    li a3,0
    li s0,6
    li a5,-5107712
    li t2,18
    li t0,4
    li t6,1
    li t5,12
.Lany_worker_1:
    mv a1,a3
    addi a3,a3,1
    beq a7,a1,.Lany_worker_2
    mv a4,a3
    bleu a1,s0,.Lany_worker_3
    addi a4,a1,3
.Lany_worker_3:
    sw a0,-2048(a5)
    sw zero,-2044(a5)
    sw a6,-2040(a5)
    sw a0,-2036(a5)
    sw zero,-2032(a5)
    or a4,t3,a4
    sw a4,-2028(a5)
    sw t2,-2020(a5)
    sw t0,-2016(a5)
    fence rw, rw
    sw t6,-1984(a5)
.Lany_worker_4:
    lw a4,-1984(a5)
    bne a4,zero,.Lany_worker_4
.Lany_worker_2:
    bne a3,t5,.Lany_worker_1
    li a3,-5111808
    li a4,10
.Lany_worker_5:
    lw a5,516(a3)
    sub a5,a5,t4
    bleu a5,a4,.Lany_worker_5
    fence rw, rw
    li a1,49152
    addi a4,a1,-1536
    addi a0,a1,-1488
    li a3,0
.Lany_worker_6:
    lw a5,0(a4)
    bgtu a2,a5,.Lany_worker_6
    addi a4,a4,4
    or a3,a3,a5
    bne a4,a0,.Lany_worker_6
    fence rw, rw
    li a5,-5046272
    lw t3,516(a5)
    addi a1,a1,-1472
    sh2add a0,t1,a1
    sltiu a5,a7,7
    sw a3,0(a0)
    addi t4,a7,3
    andi a3,a3,-4
    beq a5,zero,.Lany_worker_7
    addi t4,a7,1
.Lany_worker_7:
    li a1,128
    li a2,0
    li a5,-5042176
    li t0,18
    li t6,4
    li t5,1
    li a7,10
.Lany_worker_8:
    beq t1,a2,.Lany_worker_9
    sw a0,-2048(a5)
    sw zero,-2044(a5)
    sw a6,-2040(a5)
    sw a0,-2036(a5)
    sw zero,-2032(a5)
    or a4,t4,a1
    sw a4,-2028(a5)
    sw t0,-2020(a5)
    sw t6,-2016(a5)
    fence rw, rw
    sw t5,-1984(a5)
.Lany_worker_10:
    lw a4,-1984(a5)
    bne a4,zero,.Lany_worker_10
.Lany_worker_9:
    addi a2,a2,1
    addi a1,a1,64
    bne a2,a7,.Lany_worker_8
    li a2,-5046272
    li a4,8
.Lany_worker_11:
    lw a5,516(a2)
    sub a5,a5,t3
    bleu a5,a4,.Lany_worker_11
    fence rw, rw
    li a2,49152
    addi a4,a2,-1472
    li a0,0
    addi a2,a2,-1432
.Lany_worker_12:
    lw a5,0(a4)
    bgtu a3,a5,.Lany_worker_12
    addi a4,a4,4
    or a0,a0,a5
    bne a4,a2,.Lany_worker_12
    fence rw, rw
    lw s0,12(sp)
    andi a0,a0,3
    addi sp,sp,16
    jr ra
    .size any_worker, .-any_worker
