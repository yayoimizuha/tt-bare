    .section .text.matrix_worker,"ax",@progbits
    .align 2
    .globl matrix_worker
    .type matrix_worker, @function
matrix_worker:
    addi sp,sp,-112
    sw s0,104(sp)
    sw ra,108(sp)
    sw s1,100(sp)
    sw s2,96(sp)
    sw s3,92(sp)
    sw s4,88(sp)
    sw s5,84(sp)
    sw s6,80(sp)
    sw s7,76(sp)
    li s0,45056
.Lmatrix_worker_0:
    lw a5,0(s0)
    beq a5,zero,.Lmatrix_worker_0
    fence rw, rw
    li a5,-5169152
    lw a5,496(a5)
    li a0,3
    call encode_all
    lw s1,204(s0)
    lw a5,208(s0)
    slli s1,s1,1
    srli s1,s1,1
    li s2,-5111808
    mul s1,s1,a5
    addi s2,s2,256
    li a1,0
    li s0,45056
.Lmatrix_worker_1:
    lw a5,280(s0)
    bltu a5,a1,.Lmatrix_worker_1
    fence rw, rw
    lw a5,396(s0)
    sub a5,a1,a5
    bleu s1,a5,.Lmatrix_worker_2
    tensix 0xb2010000
    tensix 0xb20b0000
    tensix 0xb21d0000
    tensix 0xb21e0000
    tensix 0xb21f0000
    tensix 0xb20d0800
    tensix 0xb20e8010
    tensix 0xb20f8080
    tensix 0xa3200004
    tensix 0xa3220008
    li a5,1
    li a4,67108864
    sw a5,28(sp)
    li a5,63
    li a3,33554432
    addi a4,a4,512
    sw a5,32(sp)
    li a5,-4718592
    sw a3,36(sp)
    sw a3,40(sp)
    sw a3,44(sp)
    sw a3,52(sp)
    sw a4,48(sp)
    sw a4,56(sp)
    sw a4,60(sp)
    addi a0,sp,28
    addi a2,a5,36
    li a3,4718592
.Lmatrix_worker_3:
    add a4,a5,a3
    add a4,a0,a4
    lw a4,0(a4)
    addi a5,a5,4
    sw a4,-4(a5)
    bne a5,a2,.Lmatrix_worker_3
    fence rw, rw
    li a5,-1572864
    addi a5,a5,4
    sw zero, 0(a5)
    lw a4, 0(a5)
    andi a4, a4, 0
    fence rw, rw
    addi s3,a1,1
    fence rw, rw
    sw s3,408(s0)
    lw t6,8(s0)
    lw t1,200(s0)
    lw t0,12(s0)
    mul t1,a1,t1
    slli t1,t1,2
    beq t0,zero,.Lmatrix_worker_4
    addi a3,t6,7
    srli a3,a3,3
    lui t3,%hi(mods)
    li t4,16777216
    add a3,a3,t6
    addi t3,t3,%lo(mods)
    addi t4,t4,-256
    li a5,0
    li a7,0
    li a4,64
    li a2,48
    li s4,-1835008
    li s5,269746176
    li t2,65
.Lmatrix_worker_5:
    beq a3,zero,.Lmatrix_worker_6
    mul a2,a4,a2
    li a4,0
    slli a2,a2,10
    divu a6,t4,a2
.Lmatrix_worker_7:
    bne a5,zero,.Lmatrix_worker_8
    bgtu a2,t4,.Lmatrix_worker_9
.Lmatrix_worker_10:
    li a0,0
.Lmatrix_worker_11:
    add t5,a0,a4
    bleu a3,t5,.Lmatrix_worker_12
    addi s6,a5,4
.Lmatrix_worker_13:
    andi t5,a5,1
    tensix 0xa6010009
    tensix 0xa5000008
    add s7,t5,s2
    slli s7,s7,8
    sw s7,0(s4)
    add t5,t5,s5
    sw t5,0(s4)
    tensix 0x04000203
    tensix 0x26004000
    tensix 0x26004020
    tensix 0x26004040
    tensix 0x26004060
    tensix 0x26004080
    tensix 0x260040a0
    tensix 0x260040c0
    tensix 0x260080e0
    tensix 0x26004008
    tensix 0x26004028
    tensix 0x26004048
    tensix 0x26004068
    tensix 0x26004088
    tensix 0x260040a8
    tensix 0x260040c8
    tensix 0x260080e8
    tensix 0x26004010
    tensix 0x26004030
    tensix 0x26004050
    tensix 0x26004070
    tensix 0x26004090
    tensix 0x260040b0
    tensix 0x260040d0
    tensix 0x260080f0
    tensix 0x26004018
    tensix 0x26004038
    tensix 0x26004058
    tensix 0x26004078
    tensix 0x26004098
    tensix 0x260040b8
    tensix 0x260040d8
    tensix 0x26c0c0f8
    tensix 0x01800000
    tensix 0xa2010010
    tensix 0xa4000004
    addi a5,a5,1
    bne a5,s6,.Lmatrix_worker_13
    addi a0,a0,1
    bgtu a6,a0,.Lmatrix_worker_11
.Lmatrix_worker_12:
    add a4,a4,a6
    bleu a3,a4,.Lmatrix_worker_6
    beq a5,zero,.Lmatrix_worker_10
.Lmatrix_worker_8:
    add a0,t1,a5
    srli a0,a0,2
.Lmatrix_worker_14:
    lw t5,56(s0)
    bgtu a0,t5,.Lmatrix_worker_14
    fence rw, rw
    bleu a2,t4,.Lmatrix_worker_10
.Lmatrix_worker_9:
    bgtu a3,a4,.Lmatrix_worker_7
.Lmatrix_worker_6:
    addi a7,a7,1
    beq t0,a7,.Lmatrix_worker_15
    lbu a3,1(t3)
    addi t3,t3,1
    srli a2,a3,1
    mv a4,a2
    bleu a3,t2,.Lmatrix_worker_16
    addi a4,a3,-33
.Lmatrix_worker_16:
    mv a3,t6
    j .Lmatrix_worker_5
.Lmatrix_worker_15:
    add t1,t1,a5
.Lmatrix_worker_4:
    li a5,-1572864
    addi a5,a5,4
    sw zero, 0(a5)
    lw a4, 0(a5)
    andi a4, a4, 0
    fence rw, rw
    fence rw, rw
    sw t1,64(s0)
    fence rw, rw
    li a0,3
    sw s3,84(s0)
    sw a1,12(sp)
    call round_worker
    lw a1,12(sp)
    li a0,3
    call recompute
    mv a1,s3
    j .Lmatrix_worker_1
.Lmatrix_worker_2:
    lw ra,108(sp)
    lw s0,104(sp)
    lw s1,100(sp)
    lw s2,96(sp)
    lw s3,92(sp)
    lw s4,88(sp)
    lw s5,84(sp)
    lw s6,80(sp)
    lw s7,76(sp)
    addi sp,sp,112
    jr ra
    .size matrix_worker, .-matrix_worker
