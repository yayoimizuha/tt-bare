    .section .text.matrix_worker,"ax",@progbits
    .align 2
    .globl matrix_worker
    .type matrix_worker, @function
matrix_worker:
    addi sp,sp,-112
    sw s1,100(sp)
    sw ra,108(sp)
    sw s0,104(sp)
    sw s2,96(sp)
    sw s3,92(sp)
    sw s4,88(sp)
    sw s5,84(sp)
    sw s6,80(sp)
    sw s7,76(sp)
    li s1,45056
.Lmatrix_worker_0:
    lw a5,0(s1)
    beq a5,zero,.Lmatrix_worker_0
    fence rw, rw
    li a5,-5169152
    lw a5,496(a5)
    li a0,3
    call encode_all
    lw s0,204(s1)
    lw a5,208(s1)
    slli s0,s0,1
    srli s0,s0,1
    li s1,-5111808
    mul s0,s0,a5
    addi s1,s1,256
    li a1,0
    li s2,45056
.Lmatrix_worker_1:
    lw a5,280(s2)
    bltu a5,a1,.Lmatrix_worker_1
    fence rw, rw
    srli a5,a1,1
    bleu s0,a5,.Lmatrix_worker_2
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
    sw s3,408(s2)
    lw t6,8(s2)
    lw t3,200(s2)
    lw t0,12(s2)
    mul t3,a1,t3
    slli t3,t3,2
    beq t0,zero,.Lmatrix_worker_4
    addi a2,t6,7
    srli a2,a2,3
    lui t4,%hi(mods)
    li t5,16777216
    add a2,a2,t6
    addi t4,t4,%lo(mods)
    addi t5,t5,-256
    li a5,0
    li a7,0
    li a4,64
    li a3,48
    li s4,-1835008
    li s5,269746176
    li t2,65
.Lmatrix_worker_5:
    beq a2,zero,.Lmatrix_worker_6
    mul a4,a4,a3
    li a3,0
    slli a0,a4,10
    divu a6,t5,a0
.Lmatrix_worker_7:
    bne a5,zero,.Lmatrix_worker_8
    bgtu a0,t5,.Lmatrix_worker_9
.Lmatrix_worker_10:
    li a4,0
.Lmatrix_worker_11:
    add t1,a4,a3
    bgeu t1,a2,.Lmatrix_worker_12
    mv t1,a5
    addi a5,a5,4
.Lmatrix_worker_13:
    andi s6,t1,1
    tensix 0xa6010009
    tensix 0xa5000008
    add s7,s6,s1
    slli s7,s7,8
    sw s7,0(s4)
    add s6,s6,s5
    sw s6,0(s4)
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
    addi t1,t1,1
    bne a5,t1,.Lmatrix_worker_13
    addi a4,a4,1
    bgtu a6,a4,.Lmatrix_worker_11
.Lmatrix_worker_12:
    add a3,a3,a6
    bleu a2,a3,.Lmatrix_worker_6
    beq a5,zero,.Lmatrix_worker_10
.Lmatrix_worker_8:
    add a4,t3,a5
    srli a4,a4,2
.Lmatrix_worker_14:
    lw t1,56(s2)
    bgtu a4,t1,.Lmatrix_worker_14
    fence rw, rw
    bleu a0,t5,.Lmatrix_worker_10
.Lmatrix_worker_9:
    bgtu a2,a3,.Lmatrix_worker_7
.Lmatrix_worker_6:
    addi a7,a7,1
    beq t0,a7,.Lmatrix_worker_15
    lbu a2,1(t4)
    addi t4,t4,1
    srli a3,a2,1
    mv a4,a3
    bleu a2,t2,.Lmatrix_worker_16
    addi a4,a2,-33
.Lmatrix_worker_16:
    mv a2,t6
    j .Lmatrix_worker_5
.Lmatrix_worker_15:
    add t3,t3,a5
.Lmatrix_worker_4:
    li a5,-1572864
    addi a5,a5,4
    sw zero, 0(a5)
    lw a4, 0(a5)
    andi a4, a4, 0
    fence rw, rw
    fence rw, rw
    sw t3,64(s2)
    fence rw, rw
    li a0,3
    sw s3,84(s2)
    sw a1,12(sp)
    call round_worker
    lw a1,12(sp)
    andi a5,a1,1
    bne a5,zero,.Lmatrix_worker_17
    mv a1,s3
    j .Lmatrix_worker_1
.Lmatrix_worker_17:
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
