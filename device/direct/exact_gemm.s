    .section .text.exact_gemm,"ax",@progbits
    .align 2
    .type exact_gemm, @function
exact_gemm:
    addi sp,sp,-208
    sw s3,188(sp)
    sw ra,204(sp)
    sw s5,180(sp)
    sw s6,176(sp)
    sw s8,168(sp)
    mv s3,a0
    li a4,45056
.Lexact_gemm_0:
    lw a5,0(a4)
    beq a5,zero,.Lexact_gemm_0
    fence rw, rw
    lw a3,236(a4)
    lw a5,240(a4)
    lw s6,244(a4)
    lw s5,248(a4)
    sw a3,60(sp)
    add a2,s5,a5
    add a3,s5,a3
    addi a2,a2,-1
    addi a3,a3,-1
    divu a1,a2,s5
    sw a5,56(sp)
    lw a5,16(a4)
    lw a2,20(a4)
    divu a4,a3,s5
    mul a4,a4,a1
    sw a1,44(sp)
    sw a4,24(sp)
    li a3,1
    li a4,-5111808
    bne s3,a3,.Lexact_gemm_1
    li a4,-5046272
.Lexact_gemm_1:
    sw a4,88(sp)
    addi a5,a5,2
    li a3,6
    slli a5,a5,6
    addi a4,a2,3
    bgtu a2,a3,.Lexact_gemm_2
    addi a4,a2,1
.Lexact_gemm_2:
    or a5,a5,a4
    sw a5,92(sp)
    li a5,1
    bne s3,a5,.Lexact_gemm_3
    li a5,45056
    lw s8,216(a5)
    li a5,2
    sw a5,108(sp)
    lw a5,24(sp)
    bgeu s8,a5,.Lexact_gemm_4
.Lexact_gemm_5:
    li a4,12288
    addi a4,a4,-960
    addi a5,s3,-1
    add a4,s3,a4
    seqz a5,a5
    slli a3,a4,2
    slli a5,a5,19
    li a4,65536
    add a5,a5,a4
    sw a5,68(sp)
    li a5,-1431654400
    addi a5,a5,-1365
    addi a4,a3,8
    sw a5,32(sp)
    slli a5,s5,3
    sw s1,196(sp)
    sw s2,192(sp)
    sw s0,200(sp)
    sw s4,184(sp)
    sw s7,172(sp)
    sw s9,164(sp)
    sw s10,160(sp)
    sw s11,156(sp)
    sw a3,64(sp)
    sw a4,20(sp)
    sw a5,40(sp)
    sw zero,16(sp)
    sw zero,36(sp)
    li s2,0
    li s1,16384
.Lexact_gemm_6:
    lw a5,44(sp)
    divu a4,s8,a5
    remu a5,s8,a5
    mul a3,a5,s5
    lw a5,60(sp)
    mul a4,a4,s5
    sw a3,52(sp)
    sub s9,a5,a4
    lw a5,56(sp)
    minu s9,s9,s5
    sw a4,48(sp)
    sub a5,a5,a3
    minu a5,a5,s5
    sw a5,12(sp)
    beq s6,zero,.Lexact_gemm_7
    sw a4,28(sp)
    mv s0,s9
    beq s3,zero,.Lexact_gemm_8
    sw a3,28(sp)
    mv s0,a5
.Lexact_gemm_8:
    lw a5,28(sp)
    slli s0,s0,10
    srli s7,a5,7
    lw a5,32(sp)
    li s4,0
    mulhu a5,s7,a5
    sw a5,72(sp)
    srli a5,a5,3
    sh1add a5,a5,a5
    sw a5,76(sp)
.Lexact_gemm_9:
    li a4,4096
    mv a5,s4
    li a3,1
    add s4,s4,a4
    mv a1,s2
    minu a4,s4,s6
    add s2,s2,a3
    bleu s3,a3,.Lexact_gemm_10
.Lexact_gemm_11:
    li a2,45056
.Lexact_gemm_12:
    lw a3,256(a2)
    bltu a3,s2,.Lexact_gemm_12
    fence rw, rw
    li a2,45056
.Lexact_gemm_13:
    lw a3,260(a2)
    bltu a3,s2,.Lexact_gemm_13
    fence rw, rw
    lw a2,12(sp)
    sltu a6,s4,s6
    sub a4,a4,a5
    xori a6,a6,1
    seqz a5,a5
    mv a3,s5
    mv a1,s9
    mv a0,s3
    call compute
    fence rw, rw
    lw a5,20(sp)
    sw s2,0(a5)
    bltu s4,s6,.Lexact_gemm_9
.Lexact_gemm_7:
    beq s3,zero,.Lexact_gemm_14
.Lexact_gemm_15:
    lw a5,24(sp)
    addi s8,s8,120
    bgtu a5,s8,.Lexact_gemm_6
    lw s0,200(sp)
    lw s1,196(sp)
    lw s2,192(sp)
    lw s4,184(sp)
    lw s7,172(sp)
    lw s9,164(sp)
    lw s10,160(sp)
    lw s11,156(sp)
.Lexact_gemm_16:
    bne s3,zero,.Lexact_gemm_4
    lw a4,16(sp)
    li a5,45056
    sw a4,292(a5)
    fence rw, rw
    li a4,1
    sw a4,4(a5)
.Lexact_gemm_4:
    lw ra,204(sp)
    lw s3,188(sp)
    lw s5,180(sp)
    lw s6,176(sp)
    lw s8,168(sp)
    addi sp,sp,208
    jr ra
.Lexact_gemm_10:
    bne a1,zero,.Lexact_gemm_17
.Lexact_gemm_18:
    bleu a4,a5,.Lexact_gemm_19
    lw a2,76(sp)
    lw a3,72(sp)
    lw a0,32(sp)
    slli a1,a2,2
    srli a3,a3,2
    sub a1,s7,a1
    sh1add a3,a3,a3
    mulhu a1,a1,a0
    slli a3,a3,1
    sub a3,s7,a3
    andi a1,a1,-4
    mv t6,a5
    sw a1,8(sp)
    sh1add a1,a2,a3
    lw a3,28(sp)
    lui t0,%hi(.LeANCHOR0)
    srli a2,t6,7
    li t5,1
    andi s10,a3,127
    lw t4,68(sp)
    addi t0,t0,%lo(.LeANCHOR0)
    li a3,45056
    li t3,16
    li a0,7
    andi t2,a2,7
    srli a6,t6,10
    bne s3,t5,.Lexact_gemm_20
.Lexact_gemm_21:
    lw t1,228(a3)
    sh2add a7,t2,sp
    lw s11,8(a3)
    andi a2,a2,1
    sh1add a2,a1,a2
    mul a2,a2,s11
    lw s11,4(t0)
    add a2,a2,a6
    slli a6,a2,7
    lw a2,0(t0)
    add a6,a6,s10
    sw a2,112(sp)
    lw a2,8(t0)
    slli a6,a6,10
    sw a2,120(sp)
    lw a2,12(t0)
    sw s11,116(sp)
    sw a2,124(sp)
    lw a2,16(t0)
    sw a2,128(sp)
    lw a2,20(t0)
    sw a2,132(sp)
    lw a2,24(t0)
    sw a2,136(sp)
    lw a2,28(t0)
    sw a2,140(sp)
    lw a2,112(a7)
    add a7,a6,t1
    lw a6,8(sp)
    add a2,a6,a2
.Lexact_gemm_22:
    lw a6,108(sp)
    lw t1,88(sp)
    slli a6,a6,10
    sw a6,24(t1)
    fence rw, rw
    beq s0,zero,.Lexact_gemm_23
    srli a6,a2,3
    addi a6,a6,12
    andi t1,a2,3
    srli a2,a2,2
    sh1add t1,t1,t1
    andi a2,a2,1
    add t1,a6,t1
    slli t1,t1,6
    addi a2,a2,17
    or t1,t1,a2
    li a6,0
.Lexact_gemm_24:
    lw a2,88(sp)
    add s11,a6,a7
    sw s11,0(a2)
    sw zero,4(a2)
    sw t1,8(a2)
    add s11,a6,t4
    sw s11,12(a2)
    lw s11,92(sp)
    sw zero,16(a2)
    sw s11,20(a2)
    sw t3,28(a2)
    sub s11,s0,a6
    minu s11,s11,s1
    sw s11,32(a2)
    fence rw, rw
    sw t5,64(a2)
    addi a2,a2,64
.Lexact_gemm_25:
    lw s11,0(a2)
    bne s11,zero,.Lexact_gemm_25
    add a6,a6,s1
    bgtu s0,a6,.Lexact_gemm_24
.Lexact_gemm_23:
    addi t6,t6,128
    beq t2,a0,.Lexact_gemm_26
    bgtu a4,t6,.Lexact_gemm_27
.Lexact_gemm_26:
    lw a6,88(sp)
    lw t1,108(sp)
    lw a2,256(a6)
    slli a7,a2,15
    bge a7,zero,.Lexact_gemm_28
    addi a7,a6,100
.Lexact_gemm_29:
    lw a2,0(a7)
    andi a2,a2,255
    bne a2,t3,.Lexact_gemm_29
.Lexact_gemm_28:
    addi a6,a6,576
    sh2add a6,t1,a6
.Lexact_gemm_30:
    lw a2,0(a6)
    bne a2,zero,.Lexact_gemm_30
    fence rw, rw
    bleu a4,t6,.Lexact_gemm_19
.Lexact_gemm_27:
    srli a2,t6,7
    add t4,t4,s1
    andi t2,a2,7
    srli a6,t6,10
    beq s3,t5,.Lexact_gemm_21
.Lexact_gemm_20:
    lw t1,224(a3)
    lw a7,8(a3)
    mv a2,t2
    mul a7,s7,a7
    add a7,a7,a6
    slli a7,a7,7
    add a7,a7,s10
    slli a7,a7,10
    add a7,a7,t1
    j .Lexact_gemm_22
.Lexact_gemm_19:
    fence rw, rw
    lw a3,64(sp)
    sw s2,0(a3)
    j .Lexact_gemm_11
.Lexact_gemm_17:
    li a0,45056
    addi a2,a0,264
    addi a0,a0,284
.Lexact_gemm_31:
    lw a3,0(a2)
    bltu a3,a1,.Lexact_gemm_31
    fence rw, rw
    addi a2,a2,4
    bne a2,a0,.Lexact_gemm_31
    j .Lexact_gemm_18
.Lexact_gemm_14:
    li a3,45056
    addi a4,a3,268
    addi a2,a3,284
.Lexact_gemm_32:
    lw a5,0(a4)
    bltu a5,s2,.Lexact_gemm_32
    fence rw, rw
    addi a4,a4,4
    bne a4,a2,.Lexact_gemm_32
    lw a5,88(sp)
    lw a1,208(a3)
    lw a0,92(a3)
    lw t3,516(a5)
    beq s9,zero,.Lexact_gemm_33
    lw a7,48(sp)
    lw t1,52(sp)
    li a3,-858992640
    srli a4,a7,7
    lw a2,32(sp)
    addi a3,a3,-819
    srli a6,t1,7
    mulhu a3,a4,a3
    srli a3,a3,3
    mulhu a2,a6,a2
    mul a1,a3,a1
    srli a2,a2,3
    sh2add a3,a3,a3
    add a1,a1,a2
    sh1add a2,a2,a2
    slli a3,a3,1
    slli a2,a2,2
    sub a4,a4,a3
    sub a6,a6,a2
    sh1add a4,a4,a4
    slli a3,a1,4
    sh2add a4,a4,a6
    sub a3,a3,a1
    srli a2,a4,3
    add a3,a3,a2
    slli a3,a3,7
    andi a2,a7,127
    add a3,a3,a2
    andi a1,a4,3
    srli a4,a4,2
    sh1add a1,a1,a1
    andi a2,a4,1
    addi a1,a1,12
    andi a4,t1,127
    slli a3,a3,7
    add a4,a3,a4
    addi a2,a2,17
    sh3add a4,a4,a0
    slli a3,a1,6
    or a3,a3,a2
    li a1,0
    li a2,1384448
    li a7,18
    li t1,1
.Lexact_gemm_34:
    addi a0,a5,2047
    sw a2,1(a0)
    lw t4,92(sp)
    addi a0,a5,2047
    sw zero,5(a0)
    addi a6,a5,2047
    sw t4,9(a6)
    sw a4,13(a6)
    sw zero,17(a6)
    sw a3,21(a6)
    mv a0,a6
    sw a7,29(a6)
    lw a6,40(sp)
    sw a6,33(a0)
    fence rw, rw
    addi a5,a5,2047
    addi a5,a5,65
    sw t1,0(a5)
.Lexact_gemm_35:
    lw a0,0(a5)
    bne a0,zero,.Lexact_gemm_35
    lw a5,40(sp)
    addi a1,a1,1
    add a2,a2,a5
    addi a4,a4,1024
    lw a5,88(sp)
    bne s9,a1,.Lexact_gemm_34
    addi a5,a5,516
.Lexact_gemm_36:
    lw a4,0(a5)
    sub a4,a4,t3
    bgtu s9,a4,.Lexact_gemm_36
.Lexact_gemm_37:
    fence rw, rw
    lw a4,12(sp)
    lw a3,16(sp)
    mul s9,a4,s9
    lw a4,36(sp)
    add a3,a3,s9
    addi a4,a4,1
    li a5,45056
    sw a4,36(sp)
    sw a3,16(sp)
    sw a4,288(a5)
    j .Lexact_gemm_15
.Lexact_gemm_33:
    lw a5,516(a5)
    j .Lexact_gemm_37
.Lexact_gemm_3:
    sw a5,108(sp)
    li a5,45056
    lw s8,216(a5)
    lw a5,24(sp)
    sw zero,16(sp)
    bgtu a5,s8,.Lexact_gemm_5
    j .Lexact_gemm_16
    .size exact_gemm, .-exact_gemm
