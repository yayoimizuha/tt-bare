    .section .text.encode_all,"ax",@progbits
    .align 2
    .type encode_all, @function
encode_all:
    li a5,-5169152
    lw a5,496(a5)
    addi sp,sp,-304
    li a4,45056
    sw a5,88(sp)
    lw a5,8(a4)
    lw a3,204(a4)
    sw a5,12(sp)
    lw a5,208(a4)
    sh2add a3,a3,a3
    lw a2,16(a4)
    sh1add a5,a5,a5
    lw a6,20(a4)
    slli a4,a5,2
    sh1add a4,a3,a4
    li a1,-5111808
    sw a4,72(sp)
    slli a4,a3,1
    sw s4,280(sp)
    addi a5,a2,2
    sw a1,160(sp)
    sw a4,96(sp)
    sw ra,300(sp)
    sw s0,296(sp)
    sw s1,292(sp)
    sw s2,288(sp)
    sw s3,284(sp)
    sw s5,276(sp)
    sw s6,272(sp)
    sw s7,268(sp)
    sw s8,264(sp)
    sw s9,260(sp)
    sw s10,256(sp)
    sw s11,252(sp)
    sw a6,80(sp)
    li a1,6
    mv s4,a0
    slli a5,a5,6
    addi a4,a6,1
    bleu a6,a1,.Lencode_all_0
    addi a4,a6,3
.Lencode_all_0:
    or a5,a5,a4
    sw a5,164(sp)
    sw a5,188(sp)
    lw a5,80(sp)
    li a1,12
    li a3,1
    li a4,-5046272
    sw a5,176(sp)
    sw a2,172(sp)
    sw a1,168(sp)
    sw a3,180(sp)
    sw a4,184(sp)
    li a5,45056
    beq s4,zero,.Lencode_all_1
.Lencode_all_2:
    lw a4,436(a5)
    beq a4,zero,.Lencode_all_2
    fence rw, rw
.Lencode_all_3:
    li a5,45056
    lw s3,436(a5)
    sw zero,40(sp)
    sltiu s3,s3,2
    sw zero,16(sp)
    sw zero,64(sp)
    sw zero,60(sp)
    sw zero,56(sp)
    sw zero,36(sp)
    xori s3,s3,1
    beq s4,zero,.Lencode_all_4
.Lencode_all_5:
    li a5,45056
    lw a5,216(a5)
    lw a4,72(sp)
    sw a5,44(sp)
    bleu a4,a5,.Lencode_all_6
.Lencode_all_7:
    li a4,808
    li s8,-1431654400
    mul a5,s4,a4
    addi a2,s8,-1365
    mulhu a5,a5,a2
    li s5,12288
    addi a3,s4,-1
    srli a5,a5,1
    mul a3,a3,a4
    lw a1,12(sp)
    mulhu a3,a3,a2
    addi s5,s5,-960
    addi a5,a5,216
    slli a4,s4,7
    slli a5,a5,4
    sw a2,20(sp)
    add s5,s4,s5
    li a2,-858992640
    addi a2,a2,-819
    slli s11,a1,3
    addi s2,a4,128
    mulhu a4,a4,a2
    slli s5,s5,2
    mulhu s2,s2,a2
    sw a5,68(sp)
    srli a5,a3,1
    snez a2,s11
    sw a5,84(sp)
    addi a5,s5,160
    sw a5,92(sp)
    sub a5,s11,a2
    sw a5,48(sp)
    addi a5,s11,2
    sw a5,52(sp)
    addi a5,a1,7
    srli s2,s2,2
    srli s1,a4,2
    sw a5,32(sp)
.Lencode_all_8:
    lw a2,44(sp)
    lw a1,96(sp)
    mv a5,a2
    sgtu a3,a1,a2
    xori a3,a3,1
    sb a3,135(sp)
    mv a4,a2
    bgtu a1,a2,.Lencode_all_9
    lw a4,20(sp)
    sub a5,a2,a1
    mulhu a4,a5,a4
    srli a2,a4,2
    sh1add a2,a2,a2
    slli a2,a2,1
    sub a2,a5,a2
    srli a4,a4,3
    sh1add a4,a4,a4
    sh1add a4,a4,a2
    slli a4,a4,1
.Lencode_all_9:
    li a2,-5169152
    lw a2,496(a2)
    sw a4,140(sp)
    addi a4,sp,135
    sw a4,144(sp)
    addi a4,sp,136
    sw a4,148(sp)
    addi a4,sp,135
    sw a4,152(sp)
    addi a4,sp,136
    sw a2,76(sp)
    sw a5,136(sp)
    sw a4,156(sp)
    bne s3,zero,.Lencode_all_10
    sw zero,28(sp)
    beq s4,zero,.Lencode_all_11
    beq s11,zero,.Lencode_all_12
.Lencode_all_13:
    lw a5,28(sp)
    li s7,0
    xori s6,a5,1
    andi s6,s6,0xff
.Lencode_all_14:
    lw a5,16(sp)
    li s10,0
    addi s9,a5,1
    bne s4,zero,.Lencode_all_15
    li t4,0
.Lencode_all_16:
    lw a3,160(sp)
    lw a4,180(sp)
    lw a5,256(a3)
    slli a2,a5,15
    bge a2,zero,.Lencode_all_17
    addi a1,a3,100
    li a2,16
.Lencode_all_18:
    lw a5,0(a1)
    andi a5,a5,255
    bne a5,a2,.Lencode_all_18
.Lencode_all_17:
    addi a3,a3,576
    sh2add a4,a4,a3
.Lencode_all_19:
    lw a5,0(a4)
    bne a5,zero,.Lencode_all_19
    fence rw, rw
    fence rw, rw
    li a5,45056
    sw s9,256(a5)
    addi s10,t4,1
    bltu s10,s11,.Lencode_all_20
.Lencode_all_21:
    andi a0,t4,1
    addi a0,a0,1
    slli a0,a0,17
    bne s3,zero,.Lencode_all_22
    beq s7,zero,.Lencode_all_23
.Lencode_all_24:
    li a3,45056
    addi a4,a3,260
    addi a3,a3,276
.Lencode_all_25:
    lw a5,0(a4)
    bltu a5,s9,.Lencode_all_25
    fence rw, rw
    addi a4,a4,4
    bne a4,a3,.Lencode_all_25
    bleu s11,s10,.Lencode_all_26
    addi s9,s9,1
    mv t4,s10
    j .Lencode_all_16
.Lencode_all_27:
    mv t4,s10
    mv s10,a5
.Lencode_all_22:
    sub s0,s11,s10
    seqz s0,s0
    seqz s8,t4
    bne s6,zero,.Lencode_all_28
    li a5,1409024
    slli a1,t4,9
    lbu a2,135(sp)
    add a1,a1,a5
    li a5,106496
.Lencode_all_29:
    mv a4,s2
    mv a3,s1
    mv a6,s8
    sw a0,8(sp)
    call rescale
    lw a0,8(sp)
    mv a4,s0
    mv a3,s8
    mv a2,s2
    mv a1,s1
    li a5,102400
    call scan_rows
.Lencode_all_30:
    beq s11,s10,.Lencode_all_31
.Lencode_all_32:
    beq s4,zero,.Lencode_all_24
    fence rw, rw
    sw s9,0(s5)
    addi s9,s9,1
    bleu s11,s10,.Lencode_all_33
.Lencode_all_15:
    li a4,45056
.Lencode_all_34:
    lw a5,256(a4)
    bltu a5,s9,.Lencode_all_34
    fence rw, rw
    andi a0,s10,1
    addi a0,a0,1
    slli a0,a0,17
    addi a5,s10,1
    bne s3,zero,.Lencode_all_27
    beq s7,zero,.Lencode_all_35
    mv s10,a5
    fence rw, rw
    sw s9,0(s5)
    addi s9,s9,1
    bgtu s11,s10,.Lencode_all_15
.Lencode_all_33:
    lw a5,48(sp)
    lw a4,16(sp)
    addi a5,a5,1
    add a5,a5,a4
    bne s6,zero,.Lencode_all_36
.Lencode_all_37:
    li a3,45056
.Lencode_all_38:
    lw a4,452(a3)
    bltu a4,a5,.Lencode_all_38
    fence rw, rw
    lw a4,448(a3)
    sw a4,16(sp)
    bne a5,a4,.Lencode_all_36
    li s7,1
    mv s6,s7
    bne s11,zero,.Lencode_all_14
.Lencode_all_12:
    lw a4,16(sp)
    li a5,4
    addi a6,a4,1
    bne s4,a5,.Lencode_all_39
    li a0,1114112
    li a4,0
    mv t4,a0
    li s6,1
    li a5,0
    li s0,45056
    li s7,-5169152
    li s10,344064
    li s9,393216
    bgtu s11,a4,.Lencode_all_40
.Lencode_all_41:
    lw a5,52(sp)
    bleu a5,s6,.Lencode_all_42
.Lencode_all_43:
    andi a5,s6,1
    slli a0,a5,17
    mv a4,s6
    addi a6,a6,1
    add a0,a0,t4
    addi s6,s6,1
    bleu s11,a4,.Lencode_all_41
.Lencode_all_40:
    lw a4,288(s0)
    bltu a4,a6,.Lencode_all_40
    sw a6,8(sp)
    fence rw, rw
    neg a5,a5
    and a1,a5,s10
    lbu a4,135(sp)
    li a3,16384
    add a1,a1,s9
    mv a2,a3
    lw s8,496(s7)
    call vector_encode
    lw a4,292(s0)
    lw a5,496(s7)
    add a5,a5,a4
    sub a5,a5,s8
    sw a5,292(s0)
    fence rw, rw
    lw a6,8(sp)
    lw a5,52(sp)
    sw a6,272(s0)
    li t4,1114112
    bgtu a5,s6,.Lencode_all_43
.Lencode_all_42:
    lw a4,16(sp)
    lw a3,52(sp)
    lw a5,44(sp)
    add a4,a4,a3
    addi a5,a5,120
    sw a4,16(sp)
    lw a4,72(sp)
    sw a5,44(sp)
    bgtu a4,a5,.Lencode_all_8
    bne s4,zero,.Lencode_all_6
.Lencode_all_44:
    li a5,-5169152
    lw a4,496(a5)
    lw a3,88(sp)
    li a5,45056
    sub a4,a4,a3
    sw a4,236(a5)
    lw a4,36(sp)
    sw a4,240(a5)
    lw a4,56(sp)
    sw a4,244(a5)
    lw a4,60(sp)
    sw a4,248(a5)
    lw a4,64(sp)
    sw a4,252(a5)
    lw a1,384(a5)
    beq s3,zero,.Lencode_all_45
    lw a5,440(a5)
    slli a5,a5,1
    or a1,a1,a5
.Lencode_all_45:
    lw s0,40(sp)
    ori a1,a1,1
    li a2,2
    mv a0,s0
    call any_worker
    bne s0,zero,.Lencode_all_46
    srli a5,a0,1
    li a4,45056
    sw a5,444(a4)
.Lencode_all_46:
    andi a5,a0,1
    li a4,45056
    addi a5,a5,20
    sw a5,12(a4)
    lw a3,12(a4)
    lw a5,40(sp)
    sw a3,388(a4)
    addi a5,a5,1
    fence rw, rw
    sw a5,276(a4)
    beq s3,zero,.Lencode_all_47
    lw a4,444(a4)
    beq a4,zero,.Lencode_all_47
    sw a5,40(sp)
    li s3,0
.Lencode_all_4:
    li a5,1376256
    li a4,1392640
.Lencode_all_48:
    sw zero,0(a5)
    addi a5,a5,4
    bne a5,a4,.Lencode_all_48
    li a5,45056
    lw a5,216(a5)
    lw a4,72(sp)
    sw a5,44(sp)
    bgtu a4,a5,.Lencode_all_7
    j .Lencode_all_44
.Lencode_all_31:
    bgeu s1,s2,.Lencode_all_49
    li a4,24576
    addi a4,a4,1024
    add a5,s1,a4
    add a4,s2,a4
    slli a2,a4,2
    lw a4,28(sp)
    xori a0,s7,1
    slli a5,a5,2
    and a0,a4,a0
    li a1,4096
    li a6,45056
    li t4,1
    j .Lencode_all_50
.Lencode_all_51:
    sw s9,448(a6)
.Lencode_all_52:
    addi a5,a5,4
    beq a5,a2,.Lencode_all_32
.Lencode_all_50:
    add a4,a5,a1
    lw a3,0(a5)
    lw a4,0(a4)
    bge a3,a4,.Lencode_all_52
    bne a0,zero,.Lencode_all_51
    sw t4,440(a6)
    j .Lencode_all_52
.Lencode_all_20:
    lbu a5,135(sp)
    li a4,12288
    addi a4,a4,-968
    add a5,a5,a4
    lw a4,152(sp)
    slli a5,a5,2
    lw a1,0(a5)
    lbu a2,0(a4)
    lw a5,156(sp)
    andi a4,s10,7
    lw a5,0(a5)
    andi a3,s10,1
    beq a2,zero,.Lencode_all_53
    lw a2,20(sp)
    mulhu a2,a5,a2
    srli a0,a2,2
    sh1add a0,a0,a0
    slli a0,a0,1
    sub a5,a5,a0
    srli a2,a2,3
    sh1add a2,a2,a2
    sh1add a5,a2,a5
    sh1add a5,a5,a3
.Lencode_all_53:
    lw a0,12(sp)
    lw a2,144(sp)
    mul a5,a0,a5
    srli a0,s10,3
    add a5,a5,a0
    lbu a2,0(a2)
    slli a5,a5,17
    add a5,a5,a1
    beq a2,zero,.Lencode_all_54
    lw a1,148(sp)
    sh2add a7,a4,sp
    lw t1,20(sp)
    lw a1,0(a1)
    lui a2,%hi(.LkANCHOR0)
    addi a2,a2,%lo(.LkANCHOR0)
    mulhu a4,a1,t1
    lw s0,0(a2)
    lw t2,4(a2)
    lw t0,8(a2)
    lw t6,12(a2)
    lw t5,16(a2)
    lw a6,20(a2)
    lw a0,24(a2)
    srli a4,a4,3
    lw a2,28(a2)
    sh1add a4,a4,a4
    slli a4,a4,2
    sub a4,a1,a4
    sw s0,208(sp)
    mulhu a4,a4,t1
    sw t2,212(sp)
    sw t0,216(sp)
    sw t6,220(sp)
    sw t5,224(sp)
    sw a6,228(sp)
    sw a0,232(sp)
    sw a2,236(sp)
    lw a2,208(a7)
    andi a4,a4,-4
    add a4,a4,a2
.Lencode_all_54:
    srli a1,a4,3
    addi a1,a1,12
    andi a2,a4,3
    srli a4,a4,2
    sh1add a2,a2,a2
    andi a4,a4,1
    add a2,a2,a1
    lw a1,180(sp)
    lw a0,160(sp)
    addi a4,a4,17
    slli a2,a2,6
    or a2,a2,a4
    slli a4,a1,10
    sw a4,24(a0)
    fence rw, rw
    slli a0,a3,17
    li a6,131072
    sub a0,a0,a5
    add a0,a0,a6
    li t6,16
    add a6,a5,a6
    li a1,16384
    li t5,1
.Lencode_all_55:
    lw a4,160(sp)
    lw a3,164(sp)
    sw a5,0(a4)
    sw zero,4(a4)
    sw a2,8(a4)
    add t0,a0,a5
    sw t0,12(a4)
    sw zero,16(a4)
    sw a3,20(a4)
    sw t6,28(a4)
    sw a1,32(a4)
    fence rw, rw
    sw t5,64(a4)
    addi a4,a4,64
.Lencode_all_56:
    lw a3,0(a4)
    bne a3,zero,.Lencode_all_56
    add a5,a5,a1
    bne a6,a5,.Lencode_all_55
    j .Lencode_all_21
.Lencode_all_28:
    li a5,106496
    mv a4,s0
    mv a3,s8
    mv a2,s2
    mv a1,s1
    sw t4,24(sp)
    sw a0,8(sp)
    call scan_rows
    lw a0,8(sp)
    lw t4,24(sp)
    bne s7,zero,.Lencode_all_30
    lw a5,28(sp)
    li a4,-106496
    seqz a5,a5
    neg a5,a5
    and a5,a5,a4
    slli a1,t4,9
    li a3,1409024
    li a4,106496
    lbu a2,135(sp)
    add a1,a1,a3
    add a5,a5,a4
    j .Lencode_all_29
.Lencode_all_35:
    mv t4,s10
    mv s10,a5
.Lencode_all_23:
    sub a4,s11,s10
    seqz a3,t4
    seqz a4,a4
    li a5,102400
    mv a2,s2
    mv a1,s1
    call scan_rows
    j .Lencode_all_32
.Lencode_all_26:
    lw a5,48(sp)
    lw a4,16(sp)
    addi a5,a5,1
    add a5,a4,a5
    sw a5,16(sp)
.Lencode_all_57:
    bne s6,zero,.Lencode_all_58
    fence rw, rw
    lw a3,16(sp)
    li a5,45056
    sw a3,452(a5)
    lw a4,448(a5)
    bne a4,a3,.Lencode_all_58
    lw a4,456(a5)
    lw a1,152(sp)
    lw a3,156(sp)
    lw a2,144(sp)
    addi a4,a4,1
    lbu a0,0(a1)
    sw a4,456(a5)
    li s6,1
    lw a5,0(a3)
    lbu a2,0(a2)
    lbu a3,135(sp)
    lw a1,148(sp)
    mv s7,s6
.Lencode_all_59:
    li a4,12288
    addi a4,a4,-968
    add a4,a3,a4
    slli a4,a4,2
    lw t1,0(a4)
    beq a0,zero,.Lencode_all_60
    lw a4,20(sp)
    mulhu a4,a5,a4
    srli a3,a4,2
    sh1add a3,a3,a3
    slli a3,a3,1
    sub a3,a5,a3
    srli a5,a4,3
    sh1add a5,a5,a5
    sh1add a5,a5,a3
    slli a5,a5,1
.Lencode_all_60:
    lw a4,12(sp)
    li a6,785
    mul a0,a4,a5
    slli a0,a0,17
    add a0,a0,t1
    beq a2,zero,.Lencode_all_61
    lw a5,0(a1)
    lw a3,20(sp)
    mulhu a4,a5,a3
    srli a4,a4,3
    sh1add a4,a4,a4
    slli a4,a4,2
    sub a6,a5,a4
    mulhu a6,a6,a3
    srli a6,a6,2
    addi a6,a6,17
    ori a6,a6,960
.Lencode_all_61:
    lw a5,180(sp)
    lw a4,160(sp)
    slli a5,a5,10
    sw a5,24(a4)
    fence rw, rw
    li a3,131072
    sub a0,a0,a3
    li t4,16
    li a2,16384
    li t3,1
    li t1,262144
.Lencode_all_62:
    lw a5,160(sp)
    add a4,a0,a3
    lw a1,164(sp)
    sw a4,0(a5)
    sw zero,4(a5)
    sw a6,8(a5)
    sw a3,12(a5)
    sw zero,16(a5)
    sw a1,20(a5)
    sw t4,28(a5)
    sw a2,32(a5)
    fence rw, rw
    sw t3,64(a5)
    addi a5,a5,64
.Lencode_all_63:
    lw a4,0(a5)
    bne a4,zero,.Lencode_all_63
    add a3,a3,a2
    bne a3,t1,.Lencode_all_62
    bne s11,zero,.Lencode_all_14
    j .Lencode_all_57
.Lencode_all_39:
    li a5,1114112
    sw a5,28(sp)
    li a5,-5169152
    lw s6,496(a5)
    li s9,1
    li s10,0
    li a3,0
    li s7,0
    li a4,45056
    bne s4,zero,.Lencode_all_64
.Lencode_all_65:
    bgtu s11,s10,.Lencode_all_66
.Lencode_all_67:
    li a5,-5169152
    lw a1,496(a5)
    li a5,1
    bgtu s10,a5,.Lencode_all_68
.Lencode_all_69:
    li a5,45056
    li a2,-5169152
    lw a7,496(a2)
    lw a4,296(a5)
    add a4,a1,a4
    sub a4,a4,s6
    sw a4,296(a5)
    lw a4,300(a5)
    add a4,a4,a7
    sub a4,a4,a1
    sw a4,300(a5)
    fence rw, rw
    sw a6,256(a5)
    bgtu s11,s9,.Lencode_all_70
    lw a0,304(a5)
    lw a4,496(a2)
    li a1,1
    add a4,a4,a0
    sub a4,a4,a7
    sw a4,304(a5)
    lw a5,496(a2)
    lw a4,496(a2)
    sub a5,a5,s6
    sw a4,76(sp)
    lw a4,36(sp)
    add a5,a4,a5
    sw a5,36(sp)
    bgtu s10,a1,.Lencode_all_71
    li s0,0
    bgtu s11,s10,.Lencode_all_72
.Lencode_all_73:
    li a4,45056
.Lencode_all_74:
    lw a5,260(a4)
    bgtu a6,a5,.Lencode_all_74
    fence rw, rw
    li a4,45056
.Lencode_all_75:
    lw a5,264(a4)
    bgtu a6,a5,.Lencode_all_75
    fence rw, rw
    li a4,45056
.Lencode_all_76:
    lw a5,268(a4)
    bltu a5,a6,.Lencode_all_76
    fence rw, rw
    li a4,-5169152
    lw a5,496(a4)
    lw a2,496(a4)
    lw a4,60(sp)
    lw a3,76(sp)
    add a5,a5,a4
    sub a5,a5,a3
    li a4,1
    sw a5,60(sp)
    bgtu s10,a4,.Lencode_all_77
.Lencode_all_78:
    bleu s11,s10,.Lencode_all_79
    fence rw, rw
    li a5,45056
    sw a6,288(a5)
.Lencode_all_79:
    li a5,-5169152
    lw a5,496(a5)
    lw a4,64(sp)
    sub a5,a5,a2
    add a5,a4,a5
    sw a5,64(sp)
    lw a5,52(sp)
    bleu a5,s9,.Lencode_all_42
.Lencode_all_80:
    andi a3,s9,1
    slli s7,a3,17
    li a5,1114112
    add a5,s7,a5
    sw a5,28(sp)
    addi a5,s9,1
    mv s10,s9
    mv s9,a5
    li a5,-5169152
    lw s6,496(a5)
    addi a6,a6,1
    li a4,45056
    beq s4,zero,.Lencode_all_65
.Lencode_all_64:
    lw a5,256(a4)
    bltu a5,a6,.Lencode_all_64
    fence rw, rw
    li a5,-5169152
    lw a5,496(a5)
    sw a5,76(sp)
    li a5,1
    bgtu s10,a5,.Lencode_all_81
    bleu s11,s10,.Lencode_all_82
    li a5,131072
    add a5,s7,a5
    sw a5,24(sp)
    lbu t6,135(sp)
    bne s3,zero,.Lencode_all_83
.Lencode_all_84:
    li t5,0
    li s0,0
    li a4,0
    beq t6,zero,.Lencode_all_85
    li t3,0
    li s0,0
    li a4,0
.Lencode_all_86:
    lw a5,84(sp)
    addi t1,a5,216
    lw a5,68(sp)
    slli s8,t1,4
    bgeu s8,a5,.Lencode_all_82
.Lencode_all_87:
    li a5,1048576
    addi t4,a5,-1
.Lencode_all_88:
    srli a5,s8,8
    srli a2,s8,13
    andi a5,a5,3
    sh2add a5,a2,a5
    srli a3,s8,6
    srli a2,s8,4
    andi a3,a3,112
    andi a2,a2,15
    add a2,a3,a2
    sh2add a3,a2,a4
    srli a0,s8,9
    slli a1,a0,10
    sw a3,8(sp)
    andi a3,s8,511
    add a1,a1,a3
    lw a3,28(sp)
    slli a0,a5,11
    sh2add s7,a1,a3
    lw a3,24(sp)
    slli a5,a5,6
    add a2,a0,a2
    sub a5,a5,s7
    sh3add s6,a2,a3
    li a3,102400
    add t6,a5,a3
    li a5,16384
    add t1,s6,a5
    j .Lencode_all_89
.Lencode_all_90:
    lw a0,0(s6)
    lw a1,4(s6)
.Lencode_all_91:
    li a3,0
    li a5,0
    bne t5,zero,.Lencode_all_92
    srli a5,a1,20
    andi a5,a5,2047
    beq a5,zero,.Lencode_all_93
    addi a5,a5,-1075
    add a5,a5,a2
    addi a3,a5,23
    li a7,30
    bgtu a3,a7,.Lencode_all_93
    and a2,a1,t4
    li a3,1048576
    add a2,a2,a3
    slli a2,a2,8
    srli a3,a0,24
    or a2,a2,a3
    slli a3,a0,8
    li a0,8
    addi t0,a5,24
    sub a5,a0,a5
    sll t2,a2,t0
    srl a0,a3,a5
    or a0,a0,t2
    andi t2,a0,1
    sll t0,a3,t0
    li a3,-2147483648
    sub a3,a3,t2
    sgtu a3,t0,a3
    add a3,a0,a3
    srl a5,a2,a5
    sltu a0,a3,a0
    add a2,a5,a0
    srai a5,a1,31
    srli a1,a1,31
    xor a2,a2,a5
    xor a5,a3,a5
    sltu a3,a3,a1
    add a5,a5,a1
    add a3,a2,a3
.Lencode_all_92:
    addi a2,s7,2047
    sw a5,0(s7)
    addi s6,s6,1024
    sw a3,1(a2)
    addi s7,s7,4
    beq s6,t1,.Lencode_all_94
.Lencode_all_89:
    add a5,t6,s7
    lw a2,0(a5)
    beq a4,zero,.Lencode_all_90
    lw a5,8(sp)
    lw a3,0(a5)
    lw a0,0(s6)
    sgt a5,a3,zero
    lw a1,4(s6)
    and a5,t3,a5
    sub a2,a2,a3
    beq a5,zero,.Lencode_all_91
    srli t0,a1,20
    andi t0,t0,2047
    and a5,a1,t4
    addi a3,a2,-1074
    beq t0,zero,.Lencode_all_95
    addi t0,t0,-1075
    li a7,1048576
    add a3,t0,a2
    or a5,a5,a7
.Lencode_all_95:
    not t0,a3
    or t2,a0,a5
    srli a7,t0,31
    seqz t0,t2
    or t0,t0,a7
    bne t0,zero,.Lencode_all_91
    ctz a5,a5
    addi a5,a5,32
    beq a0,zero,.Lencode_all_96
    ctz a5,a0
.Lencode_all_96:
    neg a3,a3
    bge a5,a3,.Lencode_all_91
    li a5,45056
    li a3,1
    sw a3,440(a5)
    j .Lencode_all_91
.Lencode_all_72:
    li a5,131072
    add a5,s7,a5
    sw a5,24(sp)
    lbu t6,135(sp)
    bne s3,zero,.Lencode_all_97
    li t5,0
    li a4,0
    li s8,0
    beq t6,zero,.Lencode_all_98
    li t3,0
    li a4,0
    li s8,0
    j .Lencode_all_87
.Lencode_all_77:
    lw a4,184(sp)
    li a3,22
    addi a4,a4,516
.Lencode_all_99:
    lw a5,0(a4)
    sub a5,a5,s0
    bleu a5,a3,.Lencode_all_99
    fence rw, rw
    j .Lencode_all_78
.Lencode_all_94:
    lw a5,68(sp)
    addi s8,s8,16
    bltu s8,a5,.Lencode_all_88
    beq s4,zero,.Lencode_all_73
.Lencode_all_82:
    fence rw, rw
    lw a5,52(sp)
    sw a6,0(s5)
    bgtu a5,s9,.Lencode_all_80
    j .Lencode_all_42
.Lencode_all_93:
    sw t6,120(sp)
    sw t1,116(sp)
    sw a6,112(sp)
    sw a4,108(sp)
    sw t3,104(sp)
    sw t5,100(sp)
    call slow_quantize
    li a4,1048576
    addi t4,a4,-1
    lw t6,120(sp)
    lw t1,116(sp)
    lw a6,112(sp)
    lw a4,108(sp)
    lw t3,104(sp)
    lw t5,100(sp)
    mv a5,a0
    mv a3,a1
    j .Lencode_all_92
.Lencode_all_81:
    neg a5,a3
    li a4,344064
    and a5,a5,a4
    lbu a0,135(sp)
    li a1,393216
    add a1,a5,a1
    mv a2,s4
    sw a6,8(sp)
    call fix97
    fence rw, rw
    lw a5,92(sp)
    lw a6,8(sp)
    sw a6,0(a5)
    bleu s11,s10,.Lencode_all_82
    li a5,131072
    add a5,s7,a5
    sw a5,24(sp)
    lbu t6,135(sp)
    beq s3,zero,.Lencode_all_84
.Lencode_all_83:
    li s0,0
.Lencode_all_97:
    lw a4,140(sp)
    andi a5,s10,-8
    add a4,s10,a4
    andi a4,a4,7
    or a4,a4,a5
    addi a4,a4,2047
    addi a4,a4,705
    slli a4,a4,9
    beq t6,zero,.Lencode_all_100
    beq a4,zero,.Lencode_all_101
    li a5,45056
    lw t5,440(a5)
    lw a5,436(a5)
    snez t5,t5
    addi a5,a5,-3
    seqz t3,a5
    bne s4,zero,.Lencode_all_86
.Lencode_all_102:
    li s8,0
    j .Lencode_all_87
.Lencode_all_100:
    li t5,0
    beq a4,zero,.Lencode_all_103
    li a5,45056
    lw t5,440(a5)
    lw t6,436(a5)
    snez t5,t5
    addi t6,t6,-3
    seqz t6,t6
.Lencode_all_103:
    beq s4,zero,.Lencode_all_104
.Lencode_all_85:
    lw a5,84(sp)
    addi t1,a5,216
    lw a5,68(sp)
    slli s8,t1,4
    bgeu s8,a5,.Lencode_all_82
.Lencode_all_98:
    li a5,24576
    addi a5,a5,1024
    sw a5,100(sp)
    li a5,1048576
    addi a7,a5,-1
.Lencode_all_105:
    srli a5,s8,8
    andi a5,a5,3
    srli a3,s8,13
    sh2add a3,a3,a5
    srli a5,s8,4
    slli a3,a3,4
    andi a5,a5,15
    add a1,a3,a5
    srli a5,s8,10
    andi a5,a5,7
    slli a2,a1,7
    slli a3,a5,4
    add a3,a3,a2
    lw a2,24(sp)
    srli a0,s8,9
    sh3add s6,a3,a2
    slli a2,a0,10
    andi a3,s8,511
    add a2,a2,a3
    lw a0,100(sp)
    lw a3,28(sp)
    slli a5,a5,6
    add a5,a5,a4
    sh2add s7,a2,a3
    add a1,a1,a0
    sub a5,a5,s7
    slli t3,a1,2
    addi t4,s6,128
    sw a5,8(sp)
    j .Lencode_all_106
.Lencode_all_107:
    lw a0,0(s6)
    lw a1,4(s6)
.Lencode_all_108:
    li a3,0
    li a5,0
    bne t5,zero,.Lencode_all_109
    srli a5,a1,20
    andi a5,a5,2047
    beq a5,zero,.Lencode_all_110
    addi a5,a5,-1075
    add a5,a5,a2
    addi a3,a5,23
    li t1,30
    bgtu a3,t1,.Lencode_all_110
    and a2,a1,a7
    li a3,1048576
    add a2,a2,a3
    slli a2,a2,8
    srli a3,a0,24
    or a2,a2,a3
    slli a3,a0,8
    li a0,8
    addi t0,a5,24
    sub a5,a0,a5
    sll t2,a2,t0
    srl a0,a3,a5
    or a0,a0,t2
    andi t2,a0,1
    sll t0,a3,t0
    li a3,-2147483648
    sub a3,a3,t2
    sgtu a3,t0,a3
    add a3,a0,a3
    srl a5,a2,a5
    sltu a0,a3,a0
    add a2,a5,a0
    srai a5,a1,31
    srli a1,a1,31
    xor a2,a2,a5
    xor a5,a3,a5
    sltu a3,a3,a1
    add a5,a5,a1
    add a3,a2,a3
.Lencode_all_109:
    addi a2,s7,2047
    sw a5,0(s7)
    addi s6,s6,8
    sw a3,1(a2)
    addi s7,s7,4
    beq s6,t4,.Lencode_all_111
.Lencode_all_106:
    lw a2,0(t3)
    beq a4,zero,.Lencode_all_107
    lw a5,8(sp)
    add a5,s7,a5
    lw a3,0(a5)
    lw a0,0(s6)
    srli a5,a3,31
    lw a1,4(s6)
    and a5,t6,a5
    add a2,a2,a3
    beq a5,zero,.Lencode_all_108
    srli a5,a1,20
    andi a5,a5,2047
    and a3,a1,a7
    addi t0,a2,-1074
    beq a5,zero,.Lencode_all_112
    addi a5,a5,-1075
    add t0,a5,a2
    li a5,1048576
    or a3,a3,a5
.Lencode_all_112:
    not a5,t0
    srli t1,a5,31
    or a5,a0,a3
    seqz a5,a5
    or a5,a5,t1
    bne a5,zero,.Lencode_all_108
    ctz a3,a3
    addi a5,a3,32
    beq a0,zero,.Lencode_all_113
    ctz a5,a0
.Lencode_all_113:
    neg t0,t0
    bge a5,t0,.Lencode_all_108
    li a5,45056
    li a3,1
    sw a3,440(a5)
    j .Lencode_all_108
.Lencode_all_110:
    sw t4,124(sp)
    sw a6,120(sp)
    sw a4,116(sp)
    sw t5,112(sp)
    sw t6,108(sp)
    sw t3,104(sp)
    call slow_quantize
    mv a5,a0
    addi a2,s7,2047
    sw a5,0(s7)
    mv a3,a1
    lw t4,124(sp)
    li a4,1048576
    addi s6,s6,8
    sw a3,1(a2)
    addi a7,a4,-1
    lw a6,120(sp)
    lw a4,116(sp)
    lw t5,112(sp)
    lw t6,108(sp)
    lw t3,104(sp)
    addi s7,s7,4
    bne s6,t4,.Lencode_all_106
.Lencode_all_111:
    lw a5,68(sp)
    addi s8,s8,16
    bltu s8,a5,.Lencode_all_105
    bne s4,zero,.Lencode_all_82
    j .Lencode_all_73
.Lencode_all_70:
    lbu a5,135(sp)
    li a4,12288
    addi a4,a4,-968
    add a5,a5,a4
    lw a4,152(sp)
    slli a5,a5,2
    lw a1,140(sp)
    lw a2,0(a5)
    lbu a0,0(a4)
    lw a4,156(sp)
    add a1,s9,a1
    lw a4,0(a4)
    andi a5,a1,7
    beq a0,zero,.Lencode_all_114
    lw a0,20(sp)
    andi a1,a1,1
    mulhu a0,a4,a0
    srli t1,a0,2
    sh1add t1,t1,t1
    slli t1,t1,1
    sub t1,a4,t1
    srli a4,a0,3
    sh1add a4,a4,a4
    sh1add a4,a4,t1
    sh1add a4,a4,a1
.Lencode_all_114:
    lw a0,12(sp)
    lw a1,144(sp)
    mul a4,a0,a4
    srli a0,s9,3
    add a4,a4,a0
    lbu a1,0(a1)
    slli a4,a4,17
    add a4,a4,a2
    beq a1,zero,.Lencode_all_115
    lw a1,148(sp)
    sh2add t3,a5,sp
    lw t4,20(sp)
    lw a1,0(a1)
    lui a2,%hi(.LkANCHOR0)
    addi a2,a2,%lo(.LkANCHOR0)
    mulhu a5,a1,t4
    lw t5,0(a2)
    lw t1,4(a2)
    lw a0,8(a2)
    lw t6,12(a2)
    lw t0,16(a2)
    lw t2,20(a2)
    lw s0,24(a2)
    srli a5,a5,3
    lw a2,28(a2)
    sh1add a5,a5,a5
    slli a5,a5,2
    sub a5,a1,a5
    sw t5,208(sp)
    mulhu a5,a5,t4
    sw t1,212(sp)
    sw a0,216(sp)
    sw t6,220(sp)
    sw t0,224(sp)
    sw t2,228(sp)
    sw s0,232(sp)
    sw a2,236(sp)
    lw a2,208(t3)
    andi a5,a5,-4
    add a5,a5,a2
.Lencode_all_115:
    srli a1,a5,3
    addi a1,a1,12
    andi a2,a5,3
    sh1add a2,a2,a2
    srli a5,a5,2
    add a2,a2,a1
    lw a1,180(sp)
    lw a0,160(sp)
    andi a5,a5,1
    addi a5,a5,17
    slli a1,a1,10
    slli a2,a2,6
    or a2,a2,a5
    sw a1,24(a0)
    fence rw, rw
    andi a0,s9,1
    slli a0,a0,17
    li t5,131072
    sub a0,a0,a4
    add a0,a0,t5
    li t0,16
    add t5,a4,t5
    li a1,16384
    li t6,1
.Lencode_all_116:
    lw a5,160(sp)
    lw t1,164(sp)
    sw a4,0(a5)
    sw zero,4(a5)
    sw a2,8(a5)
    add t2,a0,a4
    sw t2,12(a5)
    sw zero,16(a5)
    sw t1,20(a5)
    sw t0,28(a5)
    sw a1,32(a5)
    fence rw, rw
    sw t6,64(a5)
    addi a5,a5,64
.Lencode_all_117:
    lw s0,0(a5)
    bne s0,zero,.Lencode_all_117
    add a4,a4,a1
    bne a4,t5,.Lencode_all_116
    li a2,-5169152
    li a1,45056
    lw a5,304(a1)
    lw a0,496(a2)
    li a4,1
    add a5,a5,a0
    sub a5,a5,a7
    sw a5,304(a1)
    lw a5,496(a2)
    lw a2,496(a2)
    sub a5,a5,s6
    sw a2,76(sp)
    lw a2,36(sp)
    add a5,a2,a5
    sw a5,36(sp)
    bleu s10,a4,.Lencode_all_72
.Lencode_all_71:
    neg s6,a3
    li a5,344064
    and s6,s6,a5
    li a5,393216
    add s6,s6,a5
    lbu a0,135(sp)
    mv a1,s6
    li a2,0
    sw a6,8(sp)
    call fix97
    lw a6,8(sp)
    li a4,45056
.Lencode_all_118:
    lw a5,420(a4)
    bgtu a6,a5,.Lencode_all_118
    fence rw, rw
    li a4,45056
.Lencode_all_119:
    lw a5,424(a4)
    bgtu a6,a5,.Lencode_all_119
    fence rw, rw
    li a4,45056
.Lencode_all_120:
    lw a5,428(a4)
    bltu a5,a6,.Lencode_all_120
    fence rw, rw
    lw a4,144(sp)
    lw a5,184(sp)
    lw a2,140(sp)
    lbu a3,0(a4)
    addi t3,s10,-2
    lw s0,516(a5)
    add a2,t3,a2
    andi a4,a2,7
    beq a3,zero,.Lencode_all_121
    lw a1,148(sp)
    sh2add a7,a4,sp
    lw s8,20(sp)
    lw a1,0(a1)
    lui a3,%hi(.LkANCHOR0)
    addi a3,a3,%lo(.LkANCHOR0)
    mulhu a4,a1,s8
    lw t1,0(a3)
    lw a0,4(a3)
    lw t5,8(a3)
    lw t6,12(a3)
    lw t0,16(a3)
    lw t2,20(a3)
    lw t4,24(a3)
    srli a4,a4,3
    lw a3,28(a3)
    sh1add a4,a4,a4
    slli a4,a4,2
    sub a4,a1,a4
    sw t1,208(sp)
    mulhu a4,a4,s8
    sw a0,212(sp)
    sw t5,216(sp)
    sw t6,220(sp)
    sw t0,224(sp)
    sw t2,228(sp)
    sw t4,232(sp)
    sw a3,236(sp)
    lw a3,208(a7)
    andi a4,a4,-4
    add a4,a4,a3
.Lencode_all_121:
    lw a7,80(sp)
    lw t4,20(sp)
    srli a0,a4,3
    mulhu a3,a7,t4
    lw t5,152(sp)
    srli t1,a3,1
    addi a0,a0,12
    andi a1,a4,3
    andi a3,a3,-2
    sh1add a1,a1,a1
    srli a4,a4,2
    add a3,a3,t1
    add a1,a1,a0
    andi a4,a4,1
    addi a0,a4,17
    lw t1,156(sp)
    sub a4,a7,a3
    slli a1,a1,6
    lbu a3,0(t5)
    or a1,a1,a0
    slli a4,a4,6
    add t5,a1,a4
    lw a1,0(t1)
    beq a3,zero,.Lencode_all_122
    mulhu a4,a1,t4
    andi a2,a2,1
    srli a3,a4,2
    sh1add a3,a3,a3
    slli a3,a3,1
    sub a3,a1,a3
    srli a4,a4,3
    sh1add a4,a4,a4
    sh1add a4,a4,a3
    sh1add a1,a4,a2
.Lencode_all_122:
    lbu a4,135(sp)
    li a3,12288
    addi a3,a3,-1014
    add a4,a4,a3
    slli a4,a4,2
    li a3,45056
    lw a4,0(a4)
    lw t6,200(a3)
    srli a7,t3,3
    mul t6,t6,a1
    mv a0,a7
    slli t6,t6,14
    add t6,t6,a4
    li a1,0
    li a4,0
    li t2,18
    li t1,16384
    li t0,1
    li t4,21
.Lencode_all_123:
    addi a3,a5,2047
    sw s6,1(a3)
    lw s8,188(sp)
    addi a3,a5,2047
    add a4,a4,a0
    sw zero,5(a3)
    addi a2,a5,2047
    slli a4,a4,14
    sw s8,9(a2)
    add a4,a4,t6
    sw a4,13(a2)
    sw zero,17(a2)
    sw t5,21(a2)
    sw t2,29(a2)
    sw t1,33(a2)
    fence rw, rw
    addi a5,a5,2047
    addi a5,a5,65
    sw t0,0(a5)
.Lencode_all_124:
    lw a4,0(a5)
    bne a4,zero,.Lencode_all_124
    lw a5,12(sp)
    lw a4,184(sp)
    addi a1,a1,1
    add a0,a0,a5
    add s6,s6,t1
    mv a5,a4
    beq a1,t4,.Lencode_all_125
    lw a4,32(sp)
    srli a4,a4,3
    j .Lencode_all_123
.Lencode_all_68:
    addi a2,a6,-2
    li a4,45056
.Lencode_all_126:
    lw a5,272(a4)
    bltu a5,a2,.Lencode_all_126
    fence rw, rw
    j .Lencode_all_69
.Lencode_all_66:
    lw a2,160(sp)
    lw a4,180(sp)
    lw a5,256(a2)
    slli a1,a5,15
    bge a1,zero,.Lencode_all_127
    addi a0,a2,100
    li a1,16
.Lencode_all_128:
    lw a5,0(a0)
    andi a5,a5,255
    bne a5,a1,.Lencode_all_128
.Lencode_all_127:
    addi a2,a2,576
    sh2add a4,a4,a2
.Lencode_all_129:
    lw a5,0(a4)
    bne a5,zero,.Lencode_all_129
    fence rw, rw
    j .Lencode_all_67
.Lencode_all_104:
    li s8,0
    j .Lencode_all_98
.Lencode_all_125:
    lw a0,12(sp)
    srli a5,t3,6
    add a5,a5,a0
    slli a5,a5,4
    andi a3,a7,7
    add a5,a5,a3
    slli a5,a5,10
    addi a1,a7,1
    add a5,a5,t6
    li a2,1024
    bne a0,a1,.Lencode_all_130
    li a2,8
    sub a2,a2,a3
    slli a2,a2,10
.Lencode_all_130:
    li a3,1376256
    sub a5,a5,a3
    mv t6,a3
    li t0,18
    li t2,1
.Lencode_all_131:
    addi a1,a4,2047
    sw a3,1(a1)
    lw t1,188(sp)
    addi a1,a4,2047
    sw zero,5(a1)
    addi a1,a4,2047
    sw t1,9(a1)
    add t1,a5,a3
    sw t1,13(a1)
    sw zero,17(a1)
    sw t5,21(a1)
    sw t0,29(a1)
    sw a2,33(a1)
    fence rw, rw
    addi a4,a4,2047
    addi a4,a4,65
    sw t2,0(a4)
.Lencode_all_132:
    lw s8,0(a4)
    bne s8,zero,.Lencode_all_132
    beq a3,t6,.Lencode_all_133
    bleu s11,s10,.Lencode_all_73
    li a5,131072
    add a5,s7,a5
    sw a5,24(sp)
    lbu t6,135(sp)
    bne s3,zero,.Lencode_all_97
    li t5,0
    li a4,0
    beq t6,zero,.Lencode_all_98
    li t3,0
    li a4,0
    j .Lencode_all_87
.Lencode_all_133:
    lw a4,184(sp)
    li a3,1384448
    j .Lencode_all_131
.Lencode_all_49:
    beq s4,zero,.Lencode_all_24
    fence rw, rw
    lw a5,48(sp)
    lw a4,16(sp)
    addi a5,a5,1
    sw s9,0(s5)
    add a5,a5,a4
    beq s6,zero,.Lencode_all_37
    j .Lencode_all_36
.Lencode_all_10:
    li a4,45056
    lw a4,460(a4)
    snez a2,a4
    sw a2,28(sp)
    beq s4,zero,.Lencode_all_11
    bne s11,zero,.Lencode_all_13
    sw s3,28(sp)
    lw a5,16(sp)
    bne a4,zero,.Lencode_all_37
    j .Lencode_all_12
.Lencode_all_11:
    lw a4,28(sp)
    mv a0,a3
    xori s6,a4,1
    andi s6,s6,0xff
    mv a2,a3
    addi a1,sp,136
    li s7,0
    j .Lencode_all_59
.Lencode_all_58:
    lw a5,160(sp)
    lw a7,44(sp)
    addi a3,a5,2047
    li a2,45056
    li a0,102400
    lw a1,516(a5)
    lw t1,164(sp)
    lw t3,232(a2)
    sw a0,1(a3)
    srli a2,a7,3
    mv a0,a3
    sw zero,5(a3)
    andi a4,a7,3
    srli a3,a7,2
    sh1add a4,a4,a4
    slli a2,a2,10
    sw t1,9(a0)
    add a2,a2,t3
    addi a4,a4,12
    andi a3,a3,1
    sw a2,13(a0)
    addi a3,a3,17
    slli a4,a4,6
    sw zero,17(a0)
    or a4,a4,a3
    sw a4,21(a0)
    li a2,18
    sw a2,29(a0)
    li a3,1024
    sw a3,33(a0)
    fence rw, rw
    addi a5,a5,2047
    addi a5,a5,65
    li a4,1
    sw a4,0(a5)
.Lencode_all_134:
    lw a4,0(a5)
    bne a4,zero,.Lencode_all_134
    lw a5,160(sp)
    addi a5,a5,516
.Lencode_all_135:
    lw a4,0(a5)
    beq a1,a4,.Lencode_all_135
    fence rw, rw
    li a4,12288
    lbu a5,135(sp)
    addi a4,a4,-968
    add a5,a5,a4
    li a4,-5169152
    lw a4,496(a4)
    lw a2,76(sp)
    lw a3,152(sp)
    sub a4,a4,a2
    lw a2,56(sp)
    slli a5,a5,2
    add a4,a2,a4
    lw a1,0(a5)
    lw a2,140(sp)
    sw a4,56(sp)
    lbu a3,0(a3)
    lw a4,156(sp)
    andi a5,a2,7
    lw a4,0(a4)
    beq a3,zero,.Lencode_all_136
    lw a3,20(sp)
    andi a0,a2,1
    mulhu a3,a4,a3
    srli a2,a3,2
    sh1add a2,a2,a2
    slli a2,a2,1
    sub a4,a4,a2
    srli a3,a3,3
    sh1add a3,a3,a3
    sh1add a4,a3,a4
    sh1add a4,a4,a0
.Lencode_all_136:
    lw a3,144(sp)
    lw a2,12(sp)
    lbu a3,0(a3)
    mul a4,a2,a4
    slli a4,a4,17
    add a4,a4,a1
    beq a3,zero,.Lencode_all_137
    lw a3,148(sp)
    sh2add a2,a5,sp
    lw a7,20(sp)
    lw a3,0(a3)
    lui a1,%hi(.LkANCHOR0)
    addi a1,a1,%lo(.LkANCHOR0)
    mulhu a5,a3,a7
    lw t6,0(a1)
    lw t5,4(a1)
    lw t4,8(a1)
    lw t3,12(a1)
    lw t1,16(a1)
    lw a6,20(a1)
    lw a0,24(a1)
    srli a5,a5,3
    lw a1,28(a1)
    sh1add a5,a5,a5
    slli a5,a5,2
    sub a5,a3,a5
    sw t6,208(sp)
    mulhu a5,a5,a7
    sw t5,212(sp)
    sw t4,216(sp)
    sw t3,220(sp)
    sw t1,224(sp)
    sw a6,228(sp)
    sw a0,232(sp)
    sw a1,236(sp)
    lw a3,208(a2)
    andi a5,a5,-4
    add a5,a5,a3
.Lencode_all_137:
    srli a2,a5,3
    addi a2,a2,12
    andi a3,a5,3
    srli a5,a5,2
    sh1add a3,a3,a3
    andi a5,a5,1
    add a3,a3,a2
    lw a2,180(sp)
    lw a1,160(sp)
    addi a5,a5,17
    slli a3,a3,6
    or a3,a3,a5
    slli a5,a2,10
    sw a5,24(a1)
    fence rw, rw
    li a2,131072
    sub a1,a4,a2
    li t3,16
    li a0,16384
    li t1,1
    li a6,262144
.Lencode_all_138:
    lw a4,160(sp)
    add a5,a1,a2
    lw t4,164(sp)
    sw a5,0(a4)
    sw zero,4(a4)
    sw a3,8(a4)
    sw a2,12(a4)
    sw zero,16(a4)
    sw t4,20(a4)
    sw t3,28(a4)
    sw a0,32(a4)
    fence rw, rw
    sw t1,64(a4)
    addi a4,a4,64
.Lencode_all_139:
    lw a5,0(a4)
    bne a5,zero,.Lencode_all_139
    add a2,a2,a0
    bne a2,a6,.Lencode_all_138
    j .Lencode_all_12
.Lencode_all_101:
    li t5,0
    li t3,0
    bne s4,zero,.Lencode_all_86
    j .Lencode_all_102
.Lencode_all_36:
    sw a5,16(sp)
    j .Lencode_all_12
.Lencode_all_47:
    lw ra,300(sp)
    lw s0,296(sp)
    lw s1,292(sp)
    lw s2,288(sp)
    lw s3,284(sp)
    lw s4,280(sp)
    lw s5,276(sp)
    lw s6,272(sp)
    lw s7,268(sp)
    lw s8,264(sp)
    lw s9,260(sp)
    lw s10,256(sp)
    lw s11,252(sp)
    addi sp,sp,304
    jr ra
.Lencode_all_6:
    lw a5,40(sp)
    li a4,45056
    addi a5,a5,1
.Lencode_all_140:
    lw a3,276(a4)
    bltu a3,a5,.Lencode_all_140
    fence rw, rw
    beq s3,zero,.Lencode_all_47
    lw a4,444(a4)
    beq a4,zero,.Lencode_all_47
    sw a5,40(sp)
    li s3,0
    j .Lencode_all_5
.Lencode_all_1:
    addi a0,sp,160
    call propose_shifts
    addi a5,a0,1
    fence rw, rw
    li a4,45056
    sw a5,436(a4)
    j .Lencode_all_3
    .size encode_all, .-encode_all
