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
    li a4,-1431654400
    addi a3,a4,-1365
    slli a5,a5,1
    lw a4,208(s0)
    mulhu a5,a5,a3
    srli a5,a5,1
    mul a5,a5,a4
    sw a3,28(sp)
    sw a5,8(sp)
    li a1,0
.Lunpack_worker_1:
    li a5,45056
.Lunpack_worker_2:
    lw a4,280(a5)
    bltu a4,a1,.Lunpack_worker_2
    fence rw, rw
    lw a4,396(a5)
    lw a3,8(sp)
    sub a4,a1,a4
    bleu a3,a4,.Lunpack_worker_3
    li a3,-5169152
    lw s3,8(a5)
    lw a3,496(a3)
    li a4,-2097152
    lw a7,200(a5)
    sw a3,12(sp)
    addi a0,a4,52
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
    lw a5,12(a5)
    li s1,0
    sw a5,16(sp)
    beq a5,zero,.Lunpack_worker_5
    addi a3,s3,7
    mul a7,a1,a7
    li a0,16777216
    li a2,-1341718528
    li a4,-1341325312
    li a5,-1342177280
    addi a2,a2,76
    addi a4,a4,76
    addi a5,a5,124
    srli a3,a3,3
    lui t4,%hi(mods)
    addi a0,a0,-256
    sw a2,36(sp)
    sw a4,40(sp)
    sw a5,44(sp)
    add a3,a3,s3
    addi t4,t4,%lo(mods)
    sw a0,4(sp)
    li a4,0
    li s2,0
    li a2,64
    li a5,48
.Lunpack_worker_6:
    beq a3,zero,.Lunpack_worker_7
    mul a5,a5,a2
    li a2,65536
    slli a0,a5,10
    lw a5,4(sp)
    li t0,4194304
    divu s8,a5,a0
    li t6,-1572864
    addi a5,a2,-1
    li s4,1048576
    sw a5,32(sp)
    addi t0,t0,64
    addi t6,t6,4
    li t5,0
.Lunpack_worker_8:
    bne a4,zero,.Lunpack_worker_9
.Lunpack_worker_10:
    li a5,-1114112
    li a2,550240256
    sw a2,4(a5)
    sw zero,284(a5)
    lw a2,32(sp)
    sw zero,476(a5)
    sw a2,96(a5)
    li a2,256
    sw a2,112(a5)
    sw a2,200(a5)
    sw s4,224(a5)
    sw a2,236(a5)
    li t3,1048576
    sw t0,336(a5)
    addi a2,t3,22
    sw a2,256(a5)
    li a2,16
    sw a2,260(a5)
    li a6,6
    sw a6,288(a5)
    li a2,3
    sw a2,292(a5)
    addi t1,s4,16
    sw t1,344(a5)
    addi t1,t3,22
    sw t1,448(a5)
    li t1,8
    sw t1,452(a5)
    sw a6,480(a5)
    li a6,4096
    sw a2,484(a5)
    addi a6,a6,2047
    li a2,8192
    sw a6,304(a5)
    addi a2,a2,-2033
    sw a2,496(a5)
    tensix 0xb2010000
    tensix 0xb2050004
    tensix 0xb20c0000
    tensix 0xb21c0000
    tensix 0x5e23fc00
    tensix 0x5e41fc00
    sw t0,260(a5)
    sw t0,452(a5)
    tensix 0x5e2ffc00
    tensix 0x5e4ffc00
    li a5,1
    li a2,67108864
    sw a5,60(sp)
    li a5,63
    li a6,33554432
    addi a2,a2,32
    sw a5,64(sp)
    li a5,-4718592
    sw a6,68(sp)
    sw a6,72(sp)
    sw a6,76(sp)
    sw a6,84(sp)
    sw a2,80(sp)
    sw a2,88(sp)
    sw a2,92(sp)
    addi t1,a5,36
    li a6,4718592
.Lunpack_worker_11:
    add a2,a5,a6
    add a2,sp,a2
    lw a2,60(a2)
    addi a5,a5,4
    sw a2,-4(a5)
    bne a5,t1,.Lunpack_worker_11
    fence rw, rw
    sw zero, 0(t6)
    lw a5, 0(t6)
    andi a5, a5, 0
    fence rw, rw
    lw a5,4(sp)
    bgtu a0,a5,.Lunpack_worker_12
    addi a5,a7,1
    not a2,a7
    add a5,a5,a4
    sub a2,a2,a4
    sub s10,t5,a4
    li s7,-5169152
    li t2,45056
    li s6,-1835008
    li s5,1
.Lunpack_worker_13:
    add a6,s10,a4
    bleu a3,a6,.Lunpack_worker_12
    lw s0,496(s7)
.Lunpack_worker_14:
    lw a6,48(t2)
    bltu a6,a5,.Lunpack_worker_14
    fence rw, rw
.Lunpack_worker_15:
    lw a6,52(t2)
    bltu a6,a5,.Lunpack_worker_15
    fence rw, rw
    lw a6,28(sp)
    lw t3,496(s7)
    mulhu a6,a4,a6
    srli t1,a6,1
    andi a6,a6,-2
    add a6,a6,t1
    sub t1,a4,a6
    slli a6,t1,16
    addi t1,t1,4
    sw t1,24(sp)
    lw t1,36(sp)
    sub t3,t3,s0
    add s11,a6,t1
    lw t1,40(sp)
    add s1,s1,t3
    add a6,a6,t1
    sw a6,20(sp)
    li t1,0
    andi a6,a4,1
.Lunpack_worker_16:
    mv s0,s11
.Lunpack_worker_17:
    li s9,2
    lw t3,24(sp)
    bne t1,s9,.Lunpack_worker_18
.Lunpack_worker_19:
    tensix 0xa2400006
    lw s9,44(sp)
    slli t3,t3,16
    add t3,t3,s9
    sw s0,0(s6)
    sw t3,0(s6)
    tensix 0x5160000b
    tensix 0x5460000f
    tensix 0x04000023
    tensix 0x420080c1
    tensix 0x428080c1
    tensix 0x01800000
    li t3,196608
    add s0,s0,t3
    lw t3,20(sp)
    bne t3,s0,.Lunpack_worker_17
    beq t1,s5,.Lunpack_worker_20
    li t3,2
    beq t1,t3,.Lunpack_worker_21
    add a6,a6,t3
    li t1,1
    j .Lunpack_worker_16
.Lunpack_worker_18:
    mv t3,a6
    j .Lunpack_worker_19
.Lunpack_worker_21:
    sw zero, 0(t6)
    lw a6, 0(t6)
    andi a6, a6, 0
    fence rw, rw
    fence rw, rw
    sw a5,60(t2)
    addi a5,a5,1
    add a6,a2,a5
    addi a4,a4,1
    bgtu s8,a6,.Lunpack_worker_13
.Lunpack_worker_12:
    add t5,t5,s8
    bgtu a3,t5,.Lunpack_worker_8
.Lunpack_worker_7:
    lw a5,16(sp)
    addi s2,s2,1
    beq a5,s2,.Lunpack_worker_5
    lbu a3,1(t4)
    li a0,65
    srli a5,a3,1
    addi t4,t4,1
    mv a2,a5
    bleu a3,a0,.Lunpack_worker_22
    addi a2,a3,-33
.Lunpack_worker_22:
    mv a3,s3
    j .Lunpack_worker_6
.Lunpack_worker_20:
    sw zero, 0(t6)
    lw t1, 0(t6)
    andi t1, t1, 0
    fence rw, rw
    fence rw, rw
    li t1,2
    sw a5,400(t2)
    add a6,a6,t1
    j .Lunpack_worker_16
.Lunpack_worker_9:
    add a2,a7,a4
    li a5,45056
.Lunpack_worker_23:
    lw a6,56(a5)
    bgtu a2,a6,.Lunpack_worker_23
    fence rw, rw
    j .Lunpack_worker_10
.Lunpack_worker_5:
    li a5,45056
    li a3,-5169152
    lw a4,136(a5)
    lw a3,496(a3)
    addi s0,a1,1
    add a4,a4,a3
    lw a3,12(sp)
    sub a4,a4,a3
    sw a4,136(a5)
    lw a4,140(a5)
    add a4,a4,s1
    sw a4,140(a5)
    fence rw, rw
    li a0,2
    sw s0,80(a5)
    sw a1,4(sp)
    call round_worker
    lw a1,4(sp)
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
