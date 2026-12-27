    .section .text.distribute,"ax",@progbits
    .align 2
    .type distribute, @function
distribute:
    addi sp,sp,-336
    sw s0,332(sp)
    sw s1,328(sp)
    sw s2,324(sp)
    sw s3,320(sp)
    sw s4,316(sp)
    sw s5,312(sp)
    sw s6,308(sp)
    sw s7,304(sp)
    sw s8,300(sp)
    sw s9,296(sp)
    sw s10,292(sp)
    sw s11,288(sp)
    sw a1,96(sp)
    li a5,45056
.Ldistribute_0:
    lw a4,0(a5)
    beq a4,zero,.Ldistribute_0
    fence rw, rw
    li a4,12288
    addi a4,a4,-1018
    add a4,a0,a4
    lw a6,8(a5)
    slli t4,a4,2
    lw a4,12(a5)
    lw a1,8(a5)
    mul a6,a6,a4
    lw a7,16(a5)
    lw t1,20(a5)
    lw a4,0(t4)
    seqz a3,a0
    sw a4,52(sp)
    lw a4,8(t4)
    li a2,-65536
    srli t3,a4,3
    neg a3,a3
    and a3,a3,a2
    addi t3,t3,12
    andi a2,a4,3
    sh1add a2,a2,a2
    srli a4,a4,2
    add a2,a2,t3
    li t3,-5046272
    add a3,a3,t3
    lw t3,200(a5)
    andi a5,a4,1
    lw a4,16(t4)
    addi a1,a1,7
    sw a4,12(sp)
    lw a4,96(sp)
    addi a5,a5,17
    mul a4,t3,a4
    sw t4,100(sp)
    sw a4,40(sp)
    srli a4,a1,3
    add a4,a4,a6
    sw a4,24(sp)
    slli a4,a2,6
    or a5,a4,a5
    sw a5,32(sp)
    addi t4,a7,2
    sw a3,128(sp)
    li a5,6
    slli t4,t4,6
    addi t5,t1,3
    bgtu t1,a5,.Ldistribute_1
    addi t5,t1,1
.Ldistribute_1:
    or a5,t4,t5
    sw a5,132(sp)
    li a5,-5169152
    beq a0,zero,.Ldistribute_2
    lw a5,496(a5)
    li a1,45056
    sw a5,108(sp)
    lw a5,200(a1)
    li a2,10
    sw a5,92(sp)
    li a4,2
    lw a5,204(a1)
    sw a7,140(sp)
    sw t1,144(sp)
    sw a2,136(sp)
    sw a4,148(sp)
    bne a5,zero,.Ldistribute_3
.Ldistribute_4:
    neg t3,a0
    li a1,417792
    and a1,t3,a1
    li t0,57344
    li a4,-2054848512
    add a1,a1,t0
    andi s1,t3,6
    addi a4,a4,1413
    li a6,3
    li t6,69632
    li s0,53248
    li t2,6
.Ldistribute_5:
    addi a5,a1,-2048
    addi a5,a5,-2048
.Ldistribute_6:
    sw a4,0(a5)
    addi a5,a5,4
    bne a1,a5,.Ldistribute_6
    add a2,s1,a6
    mul a2,a2,t6
    add a5,a2,s0
    add a2,a2,t0
.Ldistribute_7:
    sw a4,0(a5)
    addi a5,a5,4
    bne a2,a5,.Ldistribute_7
    addi a6,a6,1
    add a1,a1,t6
    bne a6,t2,.Ldistribute_5
    addi a1,sp,112
    addi t6,sp,120
    li a2,1
    addi t2,t1,12
    bne a0,zero,.Ldistribute_8
    li a6,-1431654400
    addi a6,a6,-1365
    li t0,6
    li s0,2
.Ldistribute_9:
    add s1,t1,a2
    sub t5,t2,a2
    mulhu a4,s1,a6
    mulhu a5,t5,a6
    srli a4,a4,3
    srli a5,a5,3
    sh1add a4,a4,a4
    slli a4,a4,2
    sh1add a5,a5,a5
    sub a4,s1,a4
    slli a5,a5,2
    sub a5,t5,a5
    addi t5,a4,3
    bgtu a4,t0,.Ldistribute_10
    addi t5,a4,1
.Ldistribute_10:
    or t5,t4,t5
    addi a4,a5,3
    bgtu a5,t0,.Ldistribute_11
    addi a4,a5,1
.Ldistribute_11:
    or a4,t4,a4
    sw a4,0(t6)
    sw t5,0(a1)
    addi t6,t6,4
    addi a1,a1,4
    beq a2,s0,.Ldistribute_12
    li a2,2
    j .Ldistribute_9
.Ldistribute_12:
    lw a4,52(sp)
    li a5,7
    bgtu a4,a5,.Ldistribute_13
    slli a1,a4,13
    li a5,57344
    add a1,a1,a5
    andi t3,t3,6
    li a2,0
    li t0,69632
    li t6,16
    li t5,8192
    li t4,1
    li a6,2
.Ldistribute_14:
    lw a5,148(sp)
    sh1add a4,a2,a2
    add a4,t3,a4
    slli a5,a5,10
    mul a4,a4,t0
    sw a5,24(a3)
    lw a5,12(sp)
    slli a3,a2,13
    add a4,a4,a1
    add a3,a3,a5
    fence rw, rw
    lw a5,128(sp)
    lw t2,132(sp)
    sw a3,0(a5)
    lw a3,32(sp)
    sw zero,4(a5)
    sw a3,8(a5)
    sw a4,12(a5)
    sw zero,16(a5)
    sw t2,20(a5)
    sw t6,28(a5)
    sw t5,32(a5)
    fence rw, rw
    sw t4,64(a5)
    addi a5,a5,64
.Ldistribute_15:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_15
    addi a5,a2,1
    lw a3,128(sp)
    li a2,1
    bne a5,a6,.Ldistribute_14
.Ldistribute_13:
    lw a4,136(sp)
    beq a4,zero,.Ldistribute_16
    lui a5,%hi(.LkANCHOR0)
    addi a5,a5,%lo(.LkANCHOR0)
    lw a2,104(a5)
    lw s6,32(a5)
    sw a2,16(sp)
    lw a2,108(a5)
    lw s5,36(a5)
    lw s4,40(a5)
    lw s3,44(a5)
    lw s2,48(a5)
    lw s1,52(a5)
    lw s0,56(a5)
    lw t2,60(a5)
    lw t0,64(a5)
    lw t6,68(a5)
    lw t5,72(a5)
    lw t4,76(a5)
    lw t3,80(a5)
    lw s7,84(a5)
    lw s8,88(a5)
    lw s9,92(a5)
    lw s10,96(a5)
    lw s11,100(a5)
    sw a2,20(sp)
    lw a2,112(a5)
    lw a5,116(a5)
    sw a2,28(sp)
    sw a5,36(sp)
    add a5,a7,a4
    sw a5,8(sp)
    addi a6,sp,192
    mv a1,a7
    j .Ldistribute_17
.Ldistribute_18:
    sh2add a4,a4,sp
    lw a5,152(a4)
    addi a1,a1,1
    sw a5,0(a6)
    lw a5,8(sp)
    addi a6,a6,4
    beq a1,a5,.Ldistribute_16
.Ldistribute_17:
    add a2,a7,t1
    addi a2,a2,12
    li a5,-1431654400
    sub a2,a2,a1
    addi a5,a5,-1365
    mulhu a5,a2,a5
    li a4,-858992640
    srli a5,a5,3
    sh1add a5,a5,a5
    slli a5,a5,2
    sub a5,a2,a5
    addi a2,sp,288
    sh2add a5,a5,a2
    lw a2,16(sp)
    addi a4,a4,-819
    sw a2,176(sp)
    mulhu a4,a1,a4
    lw a2,20(sp)
    srli a4,a4,3
    sw a2,180(sp)
    sh2add a4,a4,a4
    lw a2,28(sp)
    slli a4,a4,1
    sw a2,184(sp)
    lw a2,36(sp)
    sw s6,240(sp)
    sw s5,244(sp)
    sw s4,248(sp)
    sw s3,252(sp)
    sw s2,256(sp)
    sw s1,260(sp)
    sw s0,264(sp)
    sw t2,268(sp)
    sw t0,272(sp)
    sw t6,276(sp)
    sw t5,280(sp)
    sw t4,284(sp)
    sw t3,152(sp)
    sw s7,156(sp)
    sw s8,160(sp)
    sw s9,164(sp)
    sw s10,168(sp)
    sw s11,172(sp)
    sw a2,188(sp)
    sub a4,a1,a4
    bne a0,zero,.Ldistribute_18
    lw a5,-48(a5)
    addi a1,a1,1
    sw a5,0(a6)
    lw a5,8(sp)
    addi a6,a6,4
    bne a1,a5,.Ldistribute_17
.Ldistribute_16:
    lw a4,40(sp)
    addi a5,a0,376
    addi a2,a4,1
    sw a5,104(sp)
    slli a4,a5,7
    addi t5,sp,124
    addi a1,sp,120
    li t4,2
    li t3,4
    li t1,1
.Ldistribute_19:
    lw t6,0(a1)
    addi a6,a3,2047
    sw a2,0(a4)
    lw a7,132(sp)
    sw a4,1(a6)
    sw zero,5(a6)
    sw a7,9(a6)
    addi a7,a4,-256
    sw a7,13(a6)
    sw zero,17(a6)
    sw t6,21(a6)
    sw t4,29(a6)
    sw t3,33(a6)
    fence rw, rw
    addi a3,a3,2047
    addi a3,a3,65
    sw t1,0(a3)
.Ldistribute_20:
    lw a5,0(a3)
    bne a5,zero,.Ldistribute_20
    beq a1,t5,.Ldistribute_21
    lw a3,128(sp)
    addi a4,a4,4
    addi a1,a1,4
    j .Ldistribute_19
.Ldistribute_21:
    lw a5,24(sp)
    beq a5,zero,.Ldistribute_22
    lw a4,52(sp)
    li a5,49152
    slli a6,a4,13
    li a4,57344
    add a4,a6,a4
    slli s5,a0,7
    addi s7,a5,-1280
    addi a1,a5,-1272
    addi a3,a5,-1016
    sw a4,48(sp)
    addi a5,a5,-1276
    li a4,-1431654400
    add a1,s5,a1
    add a3,s5,a3
    add s7,s5,s7
    add s5,s5,a5
    addi a5,a4,-1365
    sw a5,76(sp)
    lw a5,100(sp)
    sw a1,88(sp)
    addi a5,a5,24
    sw a5,68(sp)
    li a5,-5169152
    lw a1,496(a5)
    lw a5,52(sp)
    sw a3,84(sp)
    sw zero,60(sp)
    sw zero,44(sp)
    sw zero,40(sp)
    sw zero,36(sp)
    li s6,7
    li a3,0
    li s3,4096
    bleu a5,s6,.Ldistribute_23
.Ldistribute_24:
    li a5,-5169152
    lw a4,496(a5)
    lw a5,36(sp)
    sub a1,a4,a1
    add a5,a5,a1
    sw a5,36(sp)
.Ldistribute_25:
    lw a5,0(s7)
    bltu a5,a2,.Ldistribute_25
.Ldistribute_26:
    lw a5,0(s5)
    bgtu a2,a5,.Ldistribute_26
    fence rw, rw
    li a5,-5169152
    lw a5,496(a5)
    lw a1,40(sp)
    sub a4,a5,a4
    add a4,a1,a4
    li t4,1
    sw a4,40(sp)
    add a4,a3,t4
    sw a5,56(sp)
    sw a4,8(sp)
    lw a5,136(sp)
    add a4,a2,t4
    sw a4,28(sp)
    beq a5,t4,.Ldistribute_27
    lw a4,76(sp)
    lw a1,128(sp)
    mulhu a4,a3,a4
    lw s4,84(sp)
    srli a6,a4,1
    andi a4,a4,-2
    add a4,a4,a6
    sub a4,a3,a4
    addi a3,a1,2047
    sw a1,64(sp)
    sw a4,72(sp)
    addi a1,a4,6
    addi s0,a4,12
    lw t1,88(sp)
    addi a4,a3,25
    sw a1,16(sp)
    sw a4,20(sp)
    addi s1,sp,192
    li t3,0
    li s8,10
    addi t0,s3,-2020
    addi t6,s3,-2016
    addi t5,s3,-1984
    li t2,69632
.Ldistribute_28:
    addi t3,t3,2
    lw a1,0(s1)
    beq t3,s8,.Ldistribute_29
.Ldistribute_30:
    bgeu t3,a5,.Ldistribute_31
.Ldistribute_32:
    bleu a1,s6,.Ldistribute_33
.Ldistribute_34:
    lw a5,8(s1)
    bleu a5,s6,.Ldistribute_35
.Ldistribute_36:
    lw a5,136(sp)
    addi s1,s1,8
    addi a4,a5,-1
    addi t1,t1,8
    addi s4,s4,8
    bltu t3,a4,.Ldistribute_28
.Ldistribute_27:
    li a5,-5169152
    lw a5,496(a5)
    lw a4,56(sp)
    sub a5,a5,a4
    lw a4,44(sp)
    add a5,a4,a5
    sw a5,44(sp)
    fence rw, rw
    lw a5,68(sp)
    lw a4,8(sp)
    sw a2,0(a5)
    lw a5,24(sp)
    lw a2,28(sp)
    beq a5,a4,.Ldistribute_37
    li a5,-5169152
    lw a1,496(a5)
    lw a5,52(sp)
    lw a3,8(sp)
    bgtu a5,s6,.Ldistribute_24
.Ldistribute_23:
    lw a4,128(sp)
    lw a7,148(sp)
    lw a5,256(a4)
    slli a6,a5,15
    bge a6,zero,.Ldistribute_38
    addi a6,a4,100
.Ldistribute_39:
    lw a5,0(a6)
    li t1,16
    andi a5,a5,255
    bne a5,t1,.Ldistribute_39
.Ldistribute_38:
    addi a4,a4,576
    sh2add a4,a7,a4
.Ldistribute_40:
    lw a5,0(a4)
    bne a5,zero,.Ldistribute_40
    fence rw, rw
    j .Ldistribute_24
.Ldistribute_35:
    lw a5,0(t1)
    bltu a5,a2,.Ldistribute_35
.Ldistribute_41:
    fence rw, rw
    j .Ldistribute_36
.Ldistribute_29:
    lw a4,24(sp)
    lw a3,8(sp)
    bleu a4,a3,.Ldistribute_30
    li a5,-5169152
    lw a5,496(a5)
    sw a5,80(sp)
    li a5,2
    bleu a3,a5,.Ldistribute_42
    addi a4,a2,-2
    li a3,45056
.Ldistribute_43:
    lw a5,60(a3)
    bgtu a4,a5,.Ldistribute_43
    fence rw, rw
.Ldistribute_42:
    lw a5,104(sp)
    addi s10,sp,128
    slli a3,a5,7
    addi a6,sp,120
    li s11,2
.Ldistribute_44:
    lw a5,128(sp)
    lw a4,28(sp)
    lw s9,0(a6)
    addi a7,a5,2047
    sw a4,0(a3)
    lw s2,132(sp)
    sw a3,1(a7)
    sw zero,5(a7)
    mv a4,a7
    sw s2,9(a7)
    addi a7,a3,-256
    sw a7,13(a4)
    sw zero,17(a4)
    sw s9,21(a4)
    sw s11,29(a4)
    li a7,4
    sw a7,33(a4)
    fence rw, rw
    addi a5,a5,2047
    addi a5,a5,65
    li a4,1
    sw a4,0(a5)
.Ldistribute_45:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_45
    addi a6,a6,4
    addi a3,a3,4
    bne s10,a6,.Ldistribute_44
    lw a5,52(sp)
    bgtu a5,s6,.Ldistribute_46
    lw a6,8(sp)
    lw a5,76(sp)
    lw a7,92(sp)
    mulhu a5,a6,a5
    li s9,69632
    srli a3,a5,1
    remu s10,a6,a7
    andi a7,a5,-2
    add a7,a7,a3
    sub a7,a6,a7
    addi a7,a7,6
    li s11,8192
.Ldistribute_47:
    lw a5,12(sp)
    sh1add a6,s10,a4
    slli a6,a6,13
    add a6,a6,a5
    mv a3,a7
    bne a0,zero,.Ldistribute_48
    addi a3,a7,-6
.Ldistribute_48:
    lw s2,48(sp)
    mul a3,a3,s9
    lw a5,148(sp)
    add a3,a3,s2
    lw s2,128(sp)
    slli a5,a5,10
    sw a5,24(s2)
    fence rw, rw
    lw a5,128(sp)
    lw s2,132(sp)
    sw a6,0(a5)
    lw a6,32(sp)
    sw zero,4(a5)
    sw a6,8(a5)
    sw a3,12(a5)
    sw zero,16(a5)
    sw s2,20(a5)
    li a3,16
    sw a3,28(a5)
    sw s11,32(a5)
    fence rw, rw
    li a3,1
    sw a3,64(a5)
    addi a5,a5,64
.Ldistribute_49:
    lw a3,0(a5)
    bne a3,zero,.Ldistribute_49
    addi a5,a4,1
    li a3,2
    addi a7,a7,3
    li a4,1
    bne a5,a3,.Ldistribute_47
.Ldistribute_46:
    li a5,-5169152
    lw a4,496(a5)
    lw a3,80(sp)
    lw a5,136(sp)
    sub a4,a4,a3
    lw a3,60(sp)
    add a4,a3,a4
    sw a4,60(sp)
    bltu t3,a5,.Ldistribute_32
.Ldistribute_31:
    bleu a1,s6,.Ldistribute_50
.Ldistribute_51:
    lw a4,128(sp)
    lw a5,256(a4)
    slli a3,a5,15
    bge a3,zero,.Ldistribute_52
    li a5,65536
    addi a1,a4,100
    addi a3,a5,-256
.Ldistribute_53:
    lw a5,0(a1)
    and a5,a5,a3
    bne a5,s3,.Ldistribute_53
.Ldistribute_52:
    addi a4,a4,592
.Ldistribute_54:
    lw a5,0(a4)
    bne a5,zero,.Ldistribute_54
    fence rw, rw
    lw a5,128(sp)
    lw a6,112(sp)
    addi a3,a5,2047
    sw a2,0(s4)
    lw a1,132(sp)
    sw s4,1(a3)
    sw zero,5(a3)
    sw a1,9(a3)
    sw t1,13(a3)
    sw zero,17(a3)
    sw a6,21(a3)
    add a4,a5,t0
    li a3,2
    sw a3,0(a4)
    add a4,a5,t6
    li a3,4
    sw a3,0(a4)
    fence rw, rw
    add a5,a5,t5
    sw t4,0(a5)
.Ldistribute_55:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_55
.Ldistribute_56:
    lw a5,0(t1)
    bgeu a5,a2,.Ldistribute_41
    lw a5,0(t1)
    bltu a5,a2,.Ldistribute_56
    j .Ldistribute_41
.Ldistribute_33:
    li a5,57344
    slli a1,a1,13
    add a7,a1,a5
    li a4,4096
    lw a5,20(sp)
    addi a4,a4,-1024
    lw a3,16(sp)
    lw s9,116(sp)
    li s11,18
    sw a4,0(a5)
    li s10,8192
.Ldistribute_57:
    mv a4,a3
    bne a0,zero,.Ldistribute_58
    addi a4,a3,-6
.Ldistribute_58:
    lw a5,128(sp)
    mul a4,a4,t2
    add a4,a4,a7
    addi a6,a5,2047
    lw s2,132(sp)
    sw a4,1(a6)
    sw zero,5(a6)
    sw s2,9(a6)
    sw a4,13(a6)
    sw zero,17(a6)
    sw s9,21(a6)
    add a4,a5,t0
    sw s11,0(a4)
    add a4,a5,t6
    sw s10,0(a4)
    fence rw, rw
    add a5,a5,t5
    sw t4,0(a5)
.Ldistribute_59:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_59
    addi a3,a3,3
    bne a3,s0,.Ldistribute_57
    lw a4,128(sp)
    lw a5,256(a4)
    slli a3,a5,15
    bge a3,zero,.Ldistribute_60
    li a5,65536
    addi a1,a4,100
    addi a3,a5,-256
.Ldistribute_61:
    lw a5,0(a1)
    and a5,a5,a3
    bne a5,s3,.Ldistribute_61
.Ldistribute_60:
    addi a4,a4,588
.Ldistribute_62:
    lw a5,0(a4)
    bne a5,zero,.Ldistribute_62
    fence rw, rw
    lw a5,128(sp)
    sw a2,0(s4)
    addi a3,a5,2047
    lw a1,132(sp)
    sw s4,1(a3)
    sw zero,5(a3)
    sw a1,9(a3)
    sw t1,13(a3)
    sw zero,17(a3)
    sw s9,21(a3)
    add a4,a5,t0
    li a3,2
    sw a3,0(a4)
    add a4,a5,t6
    li a3,4
    sw a3,0(a4)
    fence rw, rw
    add a5,a5,t5
    sw t4,0(a5)
.Ldistribute_63:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_63
    lw a5,20(sp)
    lw a3,16(sp)
    lw s11,112(sp)
    li s10,18
    sw s3,0(a5)
    li s9,8192
.Ldistribute_64:
    mv a4,a3
    bne a0,zero,.Ldistribute_65
    addi a4,a3,-6
.Ldistribute_65:
    lw a5,128(sp)
    mul a4,a4,t2
    add a4,a4,a7
    addi a6,a5,2047
    lw s2,132(sp)
    sw a4,1(a6)
    sw zero,5(a6)
    sw s2,9(a6)
    sw a4,13(a6)
    sw zero,17(a6)
    sw s11,21(a6)
    add a4,a5,t0
    sw s10,0(a4)
    add a4,a5,t6
    sw s9,0(a4)
    fence rw, rw
    add a5,a5,t5
    sw t4,0(a5)
.Ldistribute_66:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_66
    addi a3,a3,3
    bne a3,s0,.Ldistribute_64
    j .Ldistribute_34
.Ldistribute_50:
    lw a5,64(sp)
    slli a1,a1,13
    addi a4,a5,2047
    li a5,57344
    add s2,a1,a5
    lw a5,72(sp)
    lw a3,16(sp)
    lw s9,112(sp)
    addi s10,a5,12
    sw s3,25(a4)
    li s11,69632
.Ldistribute_67:
    mv a4,a3
    bne a0,zero,.Ldistribute_68
    addi a4,a3,-6
.Ldistribute_68:
    lw a5,128(sp)
    mul a4,a4,s11
    add a4,a4,s2
    addi a6,a5,2047
    lw a7,132(sp)
    sw a4,1(a6)
    sw zero,5(a6)
    sw a7,9(a6)
    sw a4,13(a6)
    sw zero,17(a6)
    sw s9,21(a6)
    mv a1,a6
    mv a4,a6
    li a6,18
    sw a6,29(a1)
    li a1,8192
    sw a1,33(a4)
    fence rw, rw
    addi a5,a5,2047
    addi a5,a5,65
    li a4,1
    sw a4,0(a5)
.Ldistribute_69:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_69
    addi a3,a3,3
    bne s10,a3,.Ldistribute_67
    j .Ldistribute_51
.Ldistribute_22:
    sw zero,60(sp)
    sw zero,44(sp)
    sw zero,40(sp)
    sw zero,36(sp)
.Ldistribute_37:
    li a3,12288
    sh2add a0,a0,a0
    addi a4,a3,-1000
    add a4,a0,a4
    slli a4,a4,2
    li a2,-5169152
    lw a5,0(a4)
    lw a2,496(a2)
    addi a3,a3,-998
    add a5,a5,a2
    lw a2,108(sp)
    add a0,a0,a3
    sub a5,a5,a2
    sw a5,0(a4)
    lw a5,4(a4)
    lw a3,36(sp)
    lw a1,40(sp)
    add a3,a5,a3
    sw a3,4(a4)
    slli a5,a0,2
    lw a2,0(a5)
    lw a3,96(sp)
    add a2,a2,a1
    sw a2,0(a5)
    lw a5,12(a4)
    lw a2,44(sp)
    addi a3,a3,1
    add a5,a5,a2
    sw a5,12(a4)
    lw a5,16(a4)
    lw a2,60(sp)
    add a5,a5,a2
    sw a5,16(a4)
    fence rw, rw
    lw a5,100(sp)
    lw s0,332(sp)
    sw a3,48(a5)
    lw s1,328(sp)
    lw s2,324(sp)
    lw s3,320(sp)
    lw s4,316(sp)
    lw s5,312(sp)
    lw s6,308(sp)
    lw s7,304(sp)
    lw s8,300(sp)
    lw s9,296(sp)
    lw s10,292(sp)
    lw s11,288(sp)
    addi sp,sp,336
    jr ra
.Ldistribute_2:
    lw a5,496(a5)
    li a2,45056
    sw a5,108(sp)
    lw a5,200(a2)
    li a4,12
    sw a5,92(sp)
    li a1,1
    lw a5,204(a2)
    sw a7,140(sp)
    sw t1,144(sp)
    sw a4,136(sp)
    sw a1,148(sp)
    beq a5,zero,.Ldistribute_4
    lw a6,208(a2)
    lw t3,96(sp)
    lw a4,16(a2)
    srli a5,t3,1
    slli a4,a4,1
    divu a5,a5,a6
    srli a4,a4,1
    sh2add a5,a5,a5
    andi a6,t3,1
    sh1add a5,a5,a4
    lw t3,92(sp)
    sh1add a6,a5,a6
    andi a4,a5,3
    mul a6,a6,t3
    sh1add a4,a4,a4
    srli t3,a5,2
    lw t6,232(a2)
    addi a2,a4,12
    andi a4,t3,1
    addi a4,a4,17
    slli a2,a2,6
    or a2,a2,a4
    lw a4,12(sp)
    slli a6,a6,14
    srli a5,a5,3
    li t3,1024
    add a4,a4,a6
    slli a5,a5,10
    add a5,a5,t6
    sw a4,12(sp)
    sw t3,24(a3)
    fence rw, rw
    lw a4,128(sp)
    lw a3,132(sp)
    sw a5,0(a4)
    sw zero,4(a4)
    sw a2,8(a4)
    li a5,49152
    sw a5,12(a4)
    sw zero,16(a4)
    sw a3,20(a4)
    li a5,16
    sw a5,28(a4)
    sw t3,32(a4)
    fence rw, rw
    sw a1,64(a4)
    addi a4,a4,64
.Ldistribute_70:
    lw a5,0(a4)
    bne a5,zero,.Ldistribute_70
    lw a5,128(sp)
    lw a4,148(sp)
    lw a3,256(a5)
    slli a2,a3,15
    bge a2,zero,.Ldistribute_71
    addi a1,a5,100
    li a2,16
.Ldistribute_72:
    lw a3,0(a1)
    andi a3,a3,255
    bne a3,a2,.Ldistribute_72
.Ldistribute_71:
    addi a5,a5,576
    sh2add a5,a4,a5
.Ldistribute_73:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_73
    fence rw, rw
    li a2,49152
    addi a5,a2,512
    addi a2,a2,1024
.Ldistribute_74:
    lw a3,0(a5)
    addi a5,a5,4
    or a4,a4,a3
    bne a5,a2,.Ldistribute_74
    lw a5,100(sp)
    lw a3,128(sp)
    sw a4,288(a5)
    j .Ldistribute_4
.Ldistribute_3:
    lw t6,96(sp)
    lw a5,208(a1)
    srli a2,t6,1
    lw a4,20(a1)
    remu a2,a2,a5
    li a5,-1431654400
    sh1add a2,a2,a2
    addi a5,a5,-1365
    sh2add a2,a2,a4
    mulhu a5,a2,a5
    lw a4,204(a1)
    srli a6,a5,2
    sh1add a6,a6,a6
    slli a6,a6,1
    sh2add a4,a4,a4
    sh1add a4,a4,a2
    sub a2,a2,a6
    lw a6,52(sp)
    srli a5,a5,3
    sh1add a5,a5,a5
    sh1add a5,a5,a2
    andi a2,a6,1
    andi a6,t6,1
    sh1add a5,a5,a2
    sh1add a5,a5,a6
    lw a6,92(sp)
    andi a2,a4,3
    mul a5,a5,a6
    srli a6,a4,2
    sh1add a2,a2,a2
    lw t3,232(a1)
    andi a6,a6,1
    srli a1,a4,3
    li t6,4096
    addi a4,a2,12
    slli a2,a1,10
    addi a1,a6,17
    addi a6,t6,-2048
    lw t6,12(sp)
    slli a5,a5,14
    add a5,t6,a5
    slli a4,a4,6
    sw a5,12(sp)
    add a2,a2,t3
    or a4,a4,a1
    sw a6,24(a3)
    fence rw, rw
    lw a5,128(sp)
    lw a1,132(sp)
    sw a2,0(a5)
    sw zero,4(a5)
    li a3,53248
    sw a4,8(a5)
    addi a4,a3,-2048
    sw a4,12(a5)
    sw zero,16(a5)
    sw a1,20(a5)
    li a4,16
    sw a4,28(a5)
    li a4,1024
    sw a4,32(a5)
    fence rw, rw
    li a4,1
    sw a4,64(a5)
    addi a5,a5,64
.Ldistribute_75:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_75
    lw a5,128(sp)
    lw a4,148(sp)
    lw a3,256(a5)
    slli a2,a3,15
    bge a2,zero,.Ldistribute_76
    addi a1,a5,100
    li a2,16
.Ldistribute_77:
    lw a3,0(a1)
    andi a3,a3,255
    bne a3,a2,.Ldistribute_77
.Ldistribute_76:
    addi a5,a5,576
    sh2add a5,a4,a5
.Ldistribute_78:
    lw a4,0(a5)
    bne a4,zero,.Ldistribute_78
    fence rw, rw
    li a2,53248
    addi a5,a2,-1536
    addi a2,a2,-1024
.Ldistribute_79:
    lw a3,0(a5)
    addi a5,a5,4
    or a4,a4,a3
    bne a5,a2,.Ldistribute_79
    lw a5,100(sp)
    lw a3,128(sp)
    sw a4,288(a5)
    j .Ldistribute_4
.Ldistribute_8:
    li a6,-858992640
    mv a5,a2
    addi a6,a6,-819
    addi t4,sp,120
    addi t0,a7,10
    li t6,2
.Ldistribute_80:
    sub a2,t0,a5
    add a4,a7,a5
    mulhu s0,a2,a6
    mulhu t2,a4,a6
    srli s0,s0,3
    srli t2,t2,3
    sh2add s0,s0,s0
    sh2add t2,t2,t2
    slli s0,s0,1
    slli t2,t2,1
    sub a2,a2,s0
    sub a4,a4,t2
    addi a2,a2,2
    addi a4,a4,2
    slli a2,a2,6
    slli a4,a4,6
    or a2,a2,t5
    or a4,a4,t5
    sw a2,0(a1)
    sw a4,0(t4)
    addi a1,a1,4
    addi t4,t4,4
    beq a5,t6,.Ldistribute_12
    li a5,2
    j .Ldistribute_80
    .size distribute, .-distribute
