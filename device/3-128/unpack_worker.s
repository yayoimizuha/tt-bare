    .section .text.unpack_worker,"ax",@progbits
    .align 2
    .globl unpack_worker
    .type unpack_worker, @function
unpack_worker:
    addi sp,sp,-160
    sw s0,152(sp)
    sw ra,156(sp)
    sw s1,148(sp)
    sw s2,144(sp)
    sw s3,140(sp)
    sw s4,136(sp)
    sw s5,132(sp)
    sw s6,128(sp)
    sw s7,124(sp)
    sw s8,120(sp)
    sw s9,116(sp)
    sw s10,112(sp)
    sw s11,108(sp)
    li s0,45056
.Lunpack_worker_0:
    lw a5,0(s0)
    beq a5,zero,.Lunpack_worker_0
    fence rw, rw
    li a5,-5169152
    lw a5,496(a5)
    li a0,2
    call encode_all
    lw a5,204(s0)
    lw a4,208(s0)
    slli a5,a5,1
    srli a5,a5,1
    mul a5,a5,a4
    li a1,0
    sw a5,12(sp)
    li a5,-1431654400
    addi a5,a5,-1365
    sw a5,44(sp)
.Lunpack_worker_1:
    li a5,45056
.Lunpack_worker_2:
    lw a4,280(a5)
    bltu a4,a1,.Lunpack_worker_2
    fence rw, rw
    lw a3,12(sp)
    srli a4,a1,1
    bleu a3,a4,.Lunpack_worker_3
    li a3,-5169152
    lw s2,8(a5)
    lw a3,496(a3)
    li a4,-2097152
    lw a7,200(a5)
    sw a3,16(sp)
    addi a0,a4,48
    li a3,0
    li a2,69632
.Lunpack_worker_4:
    srli a5,a3,4
    addi a5,a5,2047
    addi a5,a5,1280
    sw a5,0(a4)
    addi a4,a4,4
    add a3,a3,a2
    bne a4,a0,.Lunpack_worker_4
    fence rw, rw
    li a5,45056
    lw s7,12(a5)
    li t2,0
    beq s7,zero,.Lunpack_worker_5
    addi a3,s2,7
    mul a7,a1,a7
    li a0,16777216
    li a2,-1572864
    li a4,-1342177280
    li a5,-1341390848
    addi a2,a2,4
    addi a4,a4,124
    addi a5,a5,76
    srli a3,a3,3
    lui t1,%hi(mods)
    addi a0,a0,-256
    sw a2,8(sp)
    sw a4,36(sp)
    sw a5,40(sp)
    add a3,a3,s2
    addi t1,t1,%lo(mods)
    sw a0,4(sp)
    li a4,0
    li s0,0
    li a2,64
    li a5,48
.Lunpack_worker_6:
    beq a3,zero,.Lunpack_worker_7
    mul a5,a5,a2
    li a6,65536
    slli a0,a5,10
    lw a5,4(sp)
    li a2,8192
    divu s9,a5,a0
    li a5,-4718592
    li s3,1048576
    li t5,4194304
    li t4,67108864
    addi a6,a6,-1
    addi a2,a2,-2033
    addi a5,a5,36
    sw a6,24(sp)
    addi s8,s3,22
    addi t5,t5,64
    sw a2,28(sp)
    addi t4,t4,32
    sw a5,32(sp)
    li t3,0
.Lunpack_worker_8:
    bne a4,zero,.Lunpack_worker_9
.Lunpack_worker_10:
    li a5,-1114112
    li a2,550240256
    sw a2,4(a5)
    sw zero,284(a5)
    lw a2,24(sp)
    sw zero,476(a5)
    sw a2,96(a5)
    li a2,256
    sw a2,112(a5)
    sw a2,200(a5)
    sw s3,224(a5)
    sw a2,236(a5)
    sw t5,336(a5)
    sw s8,256(a5)
    li a2,16
    sw a2,260(a5)
    li a6,6
    sw a6,288(a5)
    li a2,3
    sw a2,292(a5)
    addi t6,s3,16
    sw t6,344(a5)
    sw s8,448(a5)
    li t6,8
    sw t6,452(a5)
    sw a6,480(a5)
    sw a2,484(a5)
    li a2,4096
    addi a2,a2,2047
    sw a2,304(a5)
    lw a2,28(sp)
    sw a2,496(a5)
    tensix 0xb2010000
    tensix 0xb2050004
    tensix 0xb20c0000
    tensix 0xb21c0000
    tensix 0x5e23fc00
    tensix 0x5e41fc00
    sw t5,260(a5)
    sw t5,452(a5)
    tensix 0x5e2ffc00
    tensix 0x5e4ffc00
    li a5,1
    sw a5,60(sp)
    li a5,63
    sw a5,64(sp)
    li a5,33554432
    sw a5,68(sp)
    sw a5,72(sp)
    sw a5,76(sp)
    sw a5,84(sp)
    sw t4,80(sp)
    sw t4,88(sp)
    sw t4,92(sp)
    li a5,-4718592
    li a6,4718592
.Lunpack_worker_11:
    add a2,a5,a6
    add a2,sp,a2
    lw a2,60(a2)
    addi a5,a5,4
    sw a2,-4(a5)
    lw a2,32(sp)
    bne a5,a2,.Lunpack_worker_11
    fence rw, rw
    lw a2,8(sp)
    sw zero, 0(a2)
    lw a5, 0(a2)
    andi a5, a5, 0
    fence rw, rw
    lw a5,4(sp)
    bgtu a0,a5,.Lunpack_worker_12
    addi a5,a7,1
    not a2,a7
    add a5,a5,a4
    sub a2,a2,a4
    sub s11,t3,a4
    li s6,-5169152
    li t6,45056
    li s5,-1835008
    li s4,196608
.Lunpack_worker_13:
    add a6,s11,a4
    bleu a3,a6,.Lunpack_worker_12
    lw a6,496(s6)
    mv s10,a6
.Lunpack_worker_14:
    lw a6,48(t6)
    bltu a6,a5,.Lunpack_worker_14
    fence rw, rw
.Lunpack_worker_15:
    lw a6,52(t6)
    bltu a6,a5,.Lunpack_worker_15
    fence rw, rw
    lw a6,44(sp)
    lw t0,496(s6)
    mulhu a6,a4,a6
    mv s1,t0
    srli t0,a6,1
    andi a6,a6,-2
    add t0,a6,t0
    sub a6,s1,s10
    add t2,t2,a6
    li s10,-1341784064
    sub a6,a4,t0
    slli a6,a6,16
    addi s1,s10,76
    addi s10,s10,124
    add s10,a6,s10
    lw t0,36(sp)
    sw s10,20(sp)
    lw s10,40(sp)
    add t0,a6,t0
    add s1,a6,s1
    add s10,a6,s10
.Lunpack_worker_16:
    mv a6,s1
.Lunpack_worker_17:
    tensix 0xa2400006
    sw a6,0(s5)
    sw t0,0(s5)
    tensix 0x5160000b
    tensix 0x5460000f
    tensix 0x04000023
    tensix 0x420080c1
    tensix 0x428080c1
    tensix 0x01800000
    add a6,a6,s4
    bne a6,s10,.Lunpack_worker_17
    lw a6,20(sp)
    add t0,t0,s4
    bne t0,a6,.Lunpack_worker_16
    lw t0,8(sp)
    sw zero, 0(t0)
    lw a6, 0(t0)
    andi a6, a6, 0
    fence rw, rw
    fence rw, rw
    sw a5,60(t6)
    addi a5,a5,1
    add a6,a2,a5
    addi a4,a4,1
    bgtu s9,a6,.Lunpack_worker_13
.Lunpack_worker_12:
    add t3,t3,s9
    bgtu a3,t3,.Lunpack_worker_8
.Lunpack_worker_7:
    addi s0,s0,1
    beq s7,s0,.Lunpack_worker_5
    lbu a3,1(t1)
    li a0,65
    srli a5,a3,1
    addi t1,t1,1
    mv a2,a5
    bleu a3,a0,.Lunpack_worker_18
    addi a2,a3,-33
.Lunpack_worker_18:
    mv a3,s2
    j .Lunpack_worker_6
.Lunpack_worker_9:
    add a2,a7,a4
    li a5,45056
.Lunpack_worker_19:
    lw a6,56(a5)
    bgtu a2,a6,.Lunpack_worker_19
    fence rw, rw
    j .Lunpack_worker_10
.Lunpack_worker_5:
    li a5,45056
    li a3,-5169152
    lw a4,136(a5)
    lw a3,496(a3)
    addi s0,a1,1
    add a4,a4,a3
    lw a3,16(sp)
    sub a4,a4,a3
    sw a4,136(a5)
    lw a4,140(a5)
    add a4,a4,t2
    sw a4,140(a5)
    fence rw, rw
    li a0,2
    sw s0,80(a5)
    sw a1,4(sp)
    call round_worker
    lw a1,4(sp)
    andi a5,a1,1
    bne a5,zero,.Lunpack_worker_20
    mv a1,s0
    j .Lunpack_worker_1
.Lunpack_worker_20:
    li a0,2
    call recompute
    mv a1,s0
    j .Lunpack_worker_1
.Lunpack_worker_3:
    lw ra,156(sp)
    lw s0,152(sp)
    lw s1,148(sp)
    lw s2,144(sp)
    lw s3,140(sp)
    lw s4,136(sp)
    lw s5,132(sp)
    lw s6,128(sp)
    lw s7,124(sp)
    lw s8,120(sp)
    lw s9,116(sp)
    lw s10,112(sp)
    lw s11,108(sp)
    addi sp,sp,160
    jr ra
    .size unpack_worker, .-unpack_worker
