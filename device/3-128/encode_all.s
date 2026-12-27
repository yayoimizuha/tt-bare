    .section .text.encode_all,"ax",@progbits
    .align 2
    .type encode_all, @function
encode_all:
    addi sp,sp,-320
    li a4,45056
    li a5,-5169152
    sw s2,304(sp)
    lw s2,496(a5)
    lw a5,8(a4)
    lw a3,204(a4)
    sw a5,20(sp)
    lw a5,208(a4)
    sh2add a3,a3,a3
    lw a2,16(a4)
    sh1add a5,a5,a5
    lw a6,20(a4)
    slli a4,a5,2
    sh1add a4,a3,a4
    li a1,-5111808
    sw a4,60(sp)
    slli a4,a3,1
    addi a5,a2,2
    sw a1,176(sp)
    sw a4,84(sp)
    sw ra,316(sp)
    sw s0,312(sp)
    sw s1,308(sp)
    sw s3,300(sp)
    sw s4,296(sp)
    sw s5,292(sp)
    sw s6,288(sp)
    sw s7,284(sp)
    sw s8,280(sp)
    sw s9,276(sp)
    sw s10,272(sp)
    sw s11,268(sp)
    sw a6,68(sp)
    li a1,6
    sw a0,48(sp)
    slli a5,a5,6
    addi a4,a6,1
    bleu a6,a1,.Lencode_all_0
    addi a4,a6,3
.Lencode_all_0:
    or a5,a5,a4
    sw a5,180(sp)
    li a4,-5046272
    sw a5,204(sp)
    lw a5,68(sp)
    li a1,12
    li a3,1
    sw a4,200(sp)
    lw a4,48(sp)
    sw a5,192(sp)
    sw a2,188(sp)
    sw a1,184(sp)
    sw a3,196(sp)
    li a5,45056
    beq a4,zero,.Lencode_all_1
.Lencode_all_2:
    lw a4,436(a5)
    beq a4,zero,.Lencode_all_2
    fence rw, rw
.Lencode_all_3:
    li a5,45056
    lw a5,436(a5)
    sw zero,16(sp)
    sltiu a5,a5,2
    xori s11,a5,1
    lw a5,48(sp)
    sw zero,44(sp)
    sw zero,40(sp)
    sw zero,28(sp)
    li s4,0
    li s6,0
    beq a5,zero,.Lencode_all_4
.Lencode_all_5:
    li a5,45056
    lw a7,216(a5)
    lw a5,60(sp)
    bleu a5,a7,.Lencode_all_6
.Lencode_all_7:
    lw s5,48(sp)
    li a5,-1431654400
    li a4,808
    addi a2,a5,-1365
    mul a4,s5,a4
    lw a6,20(sp)
    mulhu a4,a4,a2
    slli a5,s5,7
    li a3,12288
    sw a2,12(sp)
    li a2,-858992640
    addi a2,a2,-819
    addi a1,a5,128
    mulhu a5,a5,a2
    addi a3,a3,-960
    mulhu a1,a1,a2
    add a3,s5,a3
    slli a2,a6,3
    slli t1,a3,2
    snez a3,a2
    srli s1,a5,2
    sub a5,a2,a3
    srli a4,a4,1
    sw a5,36(sp)
    addi a5,a2,2
    addi a0,t1,160
    addi a4,a4,216
    srli s0,a1,2
    sw a5,32(sp)
    addi a5,a6,7
    sw s6,64(sp)
    sw t1,0(sp)
    sw a0,72(sp)
    sw a4,76(sp)
    sw a5,88(sp)
    sw s0,4(sp)
    mv s7,a2
    sw s2,100(sp)
    sw a7,52(sp)
    mv s6,s11
    sw s4,104(sp)
.Lencode_all_8:
    lw a2,52(sp)
    lw a1,84(sp)
    mv a5,a2
    sgtu a3,a1,a2
    xori a3,a3,1
    sb a3,151(sp)
    mv a4,a2
    bgtu a1,a2,.Lencode_all_9
    lw a4,12(sp)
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
    lw s0,496(a2)
    sw a4,156(sp)
    addi a4,sp,151
    sw a4,160(sp)
    addi a4,sp,152
    sw a4,164(sp)
    addi a4,sp,151
    sw a4,168(sp)
    addi a4,sp,152
    sw a5,152(sp)
    sw a4,172(sp)
    bne s6,zero,.Lencode_all_10
    sw zero,24(sp)
    beq s5,zero,.Lencode_all_11
    beq s7,zero,.Lencode_all_12
.Lencode_all_13:
    lw a5,24(sp)
    li s4,0
    xori s3,a5,1
    andi s3,s3,0xff
.Lencode_all_14:
    lw a5,16(sp)
    li s9,0
    addi s8,a5,1
    bne s5,zero,.Lencode_all_15
    li s11,0
.Lencode_all_16:
    lw a3,176(sp)
    lw a4,196(sp)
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
    sw s8,256(a5)
    addi s9,s11,1
    bltu s9,s7,.Lencode_all_20
.Lencode_all_21:
    andi a0,s11,1
    addi a0,a0,1
    slli a0,a0,17
    bne s6,zero,.Lencode_all_22
    beq s4,zero,.Lencode_all_23
.Lencode_all_24:
    li a3,45056
    addi a4,a3,260
    addi a3,a3,276
.Lencode_all_25:
    lw a5,0(a4)
    bltu a5,s8,.Lencode_all_25
    fence rw, rw
    addi a4,a4,4
    bne a4,a3,.Lencode_all_25
    bleu s7,s9,.Lencode_all_26
    addi s8,s8,1
    mv s11,s9
    j .Lencode_all_16
.Lencode_all_27:
    mv s11,s9
    mv s9,a5
.Lencode_all_22:
    sub s2,s7,s9
    seqz s2,s2
    seqz s10,s11
    bne s3,zero,.Lencode_all_28
    li a5,1507328
    slli a1,s11,8
    lbu a2,151(sp)
    add a1,a1,a5
    li a5,106496
.Lencode_all_29:
    lw s11,4(sp)
    mv a3,s1
    mv a4,s11
    mv a6,s10
    sw a0,8(sp)
    call rescale
    lw a0,8(sp)
    mv a4,s2
    mv a3,s10
    mv a2,s11
    mv a1,s1
    li a5,102400
    call scan_rows
.Lencode_all_30:
    beq s7,s9,.Lencode_all_31
.Lencode_all_32:
    beq s5,zero,.Lencode_all_24
    fence rw, rw
    lw a5,0(sp)
    sw s8,0(a5)
    addi s8,s8,1
    bleu s7,s9,.Lencode_all_33
.Lencode_all_15:
    li a4,45056
.Lencode_all_34:
    lw a5,256(a4)
    bltu a5,s8,.Lencode_all_34
    fence rw, rw
    andi a0,s9,1
    addi a0,a0,1
    slli a0,a0,17
    addi a5,s9,1
    bne s6,zero,.Lencode_all_27
    beq s4,zero,.Lencode_all_35
    mv s9,a5
    fence rw, rw
    lw a5,0(sp)
    sw s8,0(a5)
    addi s8,s8,1
    bgtu s7,s9,.Lencode_all_15
.Lencode_all_33:
    lw a5,36(sp)
    lw a4,16(sp)
    addi a5,a5,1
    add a5,a5,a4
    bne s3,zero,.Lencode_all_36
.Lencode_all_37:
    li a3,45056
.Lencode_all_38:
    lw a4,452(a3)
    bgtu a5,a4,.Lencode_all_38
    fence rw, rw
    lw a4,448(a3)
    sw a4,16(sp)
    bne a5,a4,.Lencode_all_36
    li s4,1
    mv s3,s4
    bne s7,zero,.Lencode_all_14
.Lencode_all_12:
    li a5,4096
    addi a5,a5,1792
    mv a6,s7
    lw t1,20(sp)
    lw s7,16(sp)
    sw a5,96(sp)
    sw zero,24(sp)
    li s10,16384
    sw s1,108(sp)
    sw s6,56(sp)
    mv a7,s5
.Lencode_all_39:
    beq a7,zero,.Lencode_all_40
.Lencode_all_41:
    lw a5,24(sp)
    li a4,-65536
    addi a5,a5,-1
    and a4,a5,a4
    li a5,196608
    add a5,a4,a5
    sw a5,16(sp)
    li a5,4
    addi s4,s7,1
    bne a7,a5,.Lencode_all_42
    li a0,1081344
    li a5,0
    mv s5,a6
    sw t1,8(sp)
    mv s6,s4
    mv s1,a0
    li a4,0
    li s8,45056
    li s0,-5169152
    li s3,344064
    li s2,393216
    li s4,1
    mv s9,a7
    bgtu s5,a5,.Lencode_all_43
.Lencode_all_44:
    lw a5,32(sp)
    bgeu s4,a5,.Lencode_all_45
.Lencode_all_46:
    lw a5,16(sp)
    andi a4,s4,1
    mul a0,a5,a4
    mv a5,s4
    addi s6,s6,1
    add a0,a0,s1
    addi s4,s4,1
    bleu s5,a5,.Lencode_all_44
.Lencode_all_43:
    lw a5,288(s8)
    bltu a5,s6,.Lencode_all_43
    fence rw, rw
    neg a1,a4
    lw s11,496(s0)
    lw a5,24(sp)
    and a1,a1,s3
    li a3,16384
    lbu a4,151(sp)
    add a1,a1,s2
    mv a2,a3
    beq a5,zero,.Lencode_all_47
    call vector_encode_wide
.Lencode_all_48:
    lw a4,292(s8)
    lw a5,496(s0)
    add a5,a5,a4
    sub a5,a5,s11
    sw a5,292(s8)
    fence rw, rw
    lw a5,32(sp)
    sw s6,272(s8)
    bltu s4,a5,.Lencode_all_46
.Lencode_all_45:
    lw t1,8(sp)
    mv a6,s5
    mv a7,s9
    j .Lencode_all_49
.Lencode_all_31:
    lw a5,4(sp)
    bgeu s1,a5,.Lencode_all_50
    lw a3,4(sp)
    li a4,24576
    addi a4,a4,1024
    add a5,s1,a4
    add a4,a3,a4
    slli a2,a4,2
    lw a4,24(sp)
    xori a0,s4,1
    slli a5,a5,2
    and a0,a4,a0
    li a1,4096
    li a6,45056
    li a7,1
    j .Lencode_all_51
.Lencode_all_52:
    sw s8,448(a6)
.Lencode_all_53:
    addi a5,a5,4
    beq a2,a5,.Lencode_all_32
.Lencode_all_51:
    add a4,a5,a1
    lw a3,0(a5)
    lw a4,0(a4)
    bge a3,a4,.Lencode_all_53
    bne a0,zero,.Lencode_all_52
    sw a7,440(a6)
    j .Lencode_all_53
.Lencode_all_54:
    li a4,344064
    neg a5,s5
    and a5,a5,a4
    lbu a0,151(sp)
    li a1,393216
    add a1,a5,a1
    mv a2,s6
    call fix97
    fence rw, rw
    lw a5,72(sp)
    sw s4,0(a5)
    bleu s1,s9,.Lencode_all_55
.Lencode_all_56:
    li s2,0
.Lencode_all_57:
    lw a5,56(sp)
    addi s5,s5,1
    lbu t0,151(sp)
    slli a4,s5,17
    bne a5,zero,.Lencode_all_58
    lw a5,24(sp)
    li s5,0
    beq a5,zero,.Lencode_all_59
.Lencode_all_60:
    lw a1,8(sp)
    mv a3,s5
    mv a0,a4
    mv a2,s6
    beq t0,zero,.Lencode_all_61
    call prepare_wide_1
    beq s6,zero,.Lencode_all_62
.Lencode_all_55:
    fence rw, rw
    lw a5,0(sp)
    sw s4,0(a5)
    lw a5,32(sp)
    bltu s0,a5,.Lencode_all_63
.Lencode_all_64:
    lw s7,80(sp)
    mv a6,s1
    mv t1,s8
    mv a7,s6
.Lencode_all_49:
    lw a3,32(sp)
    lw a5,24(sp)
    add s7,s7,a3
    li a3,1
    addi a4,a5,1
    sw a3,24(sp)
    li a5,2
    bne a4,a5,.Lencode_all_39
    sw s7,16(sp)
    lw s1,108(sp)
    lw s6,56(sp)
    mv s7,a6
    mv s5,a7
    beq a7,zero,.Lencode_all_65
.Lencode_all_66:
    lw a5,52(sp)
    lw a4,60(sp)
    addi a5,a5,120
    sw a5,52(sp)
    bgtu a4,a5,.Lencode_all_8
    lw a5,48(sp)
    mv s11,s6
    lw s2,100(sp)
    lw s6,64(sp)
    lw s4,104(sp)
    bne a5,zero,.Lencode_all_6
.Lencode_all_67:
    li a5,-5169152
    lw a4,496(a5)
    li a5,45056
    sub a4,a4,s2
    sw a4,236(a5)
    lw a4,28(sp)
    sw a4,240(a5)
    lw a4,40(sp)
    sw s6,244(a5)
    sw a4,248(a5)
    lw a4,44(sp)
    sw a4,252(a5)
    lw a1,384(a5)
    beq s11,zero,.Lencode_all_68
    lw a5,440(a5)
    slli a5,a5,1
    or a1,a1,a5
.Lencode_all_68:
    ori a1,a1,1
    li a2,2
    mv a0,s4
    call any_worker
    bne s4,zero,.Lencode_all_69
    srli a5,a0,1
    li a4,45056
    sw a5,444(a4)
.Lencode_all_69:
    andi a5,a0,1
    li a4,45056
    addi a5,a5,20
    sw a5,12(a4)
    lw a3,12(a4)
    addi a5,s4,1
    sw a3,388(a4)
    fence rw, rw
    sw a5,276(a4)
    beq s11,zero,.Lencode_all_70
    lw a4,444(a4)
    beq a4,zero,.Lencode_all_70
    mv s4,a5
    li s11,0
.Lencode_all_4:
    li a5,1474560
    li a4,1490944
.Lencode_all_71:
    sw zero,0(a5)
    addi a5,a5,4
    bne a5,a4,.Lencode_all_71
    li a5,45056
    lw a7,216(a5)
    lw a5,60(sp)
    bgtu a5,a7,.Lencode_all_7
    j .Lencode_all_67
.Lencode_all_20:
    lbu a5,151(sp)
    li a4,12288
    addi a4,a4,-968
    add a5,a5,a4
    lw a4,168(sp)
    slli a5,a5,2
    lw a1,0(a5)
    lbu a2,0(a4)
    lw a5,172(sp)
    andi a4,s9,7
    lw a5,0(a5)
    andi a3,s9,1
    beq a2,zero,.Lencode_all_72
    lw a2,12(sp)
    mulhu a2,a5,a2
    srli a0,a2,2
    sh1add a0,a0,a0
    slli a0,a0,1
    sub a5,a5,a0
    srli a2,a2,3
    sh1add a2,a2,a2
    sh1add a5,a2,a5
    sh1add a5,a5,a3
.Lencode_all_72:
    lw a0,20(sp)
    lw a2,160(sp)
    mul a5,a0,a5
    srli a0,s9,3
    add a5,a5,a0
    lbu a2,0(a2)
    slli a5,a5,17
    add a5,a5,a1
    beq a2,zero,.Lencode_all_73
    lw a1,164(sp)
    sh2add a0,a4,sp
    lw t0,12(sp)
    lw a1,0(a1)
    lui a2,%hi(.LkANCHOR0)
    addi a2,a2,%lo(.LkANCHOR0)
    mulhu a4,a1,t0
    lw t6,0(a2)
    lw t5,4(a2)
    lw t4,8(a2)
    lw t3,12(a2)
    lw t1,16(a2)
    lw a7,20(a2)
    lw a6,24(a2)
    srli a4,a4,3
    lw a2,28(a2)
    sh1add a4,a4,a4
    slli a4,a4,2
    sub a4,a1,a4
    sw t6,224(sp)
    mulhu a4,a4,t0
    sw t5,228(sp)
    sw t4,232(sp)
    sw t3,236(sp)
    sw t1,240(sp)
    sw a7,244(sp)
    sw a6,248(sp)
    sw a2,252(sp)
    lw a2,224(a0)
    andi a4,a4,-4
    add a4,a4,a2
.Lencode_all_73:
    srli a1,a4,3
    addi a1,a1,12
    andi a2,a4,3
    srli a4,a4,2
    sh1add a2,a2,a2
    andi a4,a4,1
    add a2,a2,a1
    lw a1,196(sp)
    lw a0,176(sp)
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
    li t1,16
    add a6,a5,a6
    li a1,16384
    li a7,1
.Lencode_all_74:
    lw a4,176(sp)
    lw a3,180(sp)
    sw a5,0(a4)
    sw zero,4(a4)
    sw a2,8(a4)
    add t3,a0,a5
    sw t3,12(a4)
    sw zero,16(a4)
    sw a3,20(a4)
    sw t1,28(a4)
    sw a1,32(a4)
    fence rw, rw
    sw a7,64(a4)
    addi a4,a4,64
.Lencode_all_75:
    lw a3,0(a4)
    bne a3,zero,.Lencode_all_75
    add a5,a5,a1
    bne a6,a5,.Lencode_all_74
    j .Lencode_all_21
.Lencode_all_28:
    lw a2,4(sp)
    li a5,106496
    mv a4,s2
    mv a3,s10
    mv a1,s1
    sw a0,8(sp)
    call scan_rows
    lw a0,8(sp)
    bne s4,zero,.Lencode_all_30
    lw a5,24(sp)
    li a4,-106496
    seqz a5,a5
    neg a5,a5
    and a5,a5,a4
    slli a1,s11,8
    li a3,1507328
    li a4,106496
    lbu a2,151(sp)
    add a1,a1,a3
    add a5,a5,a4
    j .Lencode_all_29
.Lencode_all_35:
    mv s11,s9
    mv s9,a5
.Lencode_all_23:
    sub a4,s7,s9
    lw a2,4(sp)
    seqz a3,s11
    seqz a4,a4
    li a5,102400
    mv a1,s1
    call scan_rows
    j .Lencode_all_32
.Lencode_all_26:
    lw a5,36(sp)
    lw a4,16(sp)
    addi a5,a5,1
    add a5,a4,a5
    sw a5,16(sp)
    bne s3,zero,.Lencode_all_76
.Lencode_all_77:
    fence rw, rw
    lw a3,16(sp)
    li a5,45056
    sw a3,452(a5)
    lw a4,448(a5)
    bne a4,a3,.Lencode_all_76
    lw a4,456(a5)
    lw a1,168(sp)
    lw a3,172(sp)
    lw a2,160(sp)
    addi a4,a4,1
    lbu a0,0(a1)
    sw a4,456(a5)
    li s3,1
    lw a5,0(a3)
    lbu a2,0(a2)
    lbu a3,151(sp)
    lw a1,164(sp)
    mv s4,s3
.Lencode_all_78:
    li a4,12288
    addi a4,a4,-968
    add a4,a3,a4
    slli a4,a4,2
    lw a7,0(a4)
    beq a0,zero,.Lencode_all_79
    lw a4,12(sp)
    mulhu a4,a5,a4
    srli a3,a4,2
    sh1add a3,a3,a3
    slli a3,a3,1
    sub a3,a5,a3
    srli a5,a4,3
    sh1add a5,a5,a5
    sh1add a5,a5,a3
    slli a5,a5,1
.Lencode_all_79:
    lw a4,20(sp)
    li a6,785
    mul a0,a4,a5
    slli a0,a0,17
    add a0,a0,a7
    beq a2,zero,.Lencode_all_80
    lw a5,0(a1)
    lw a3,12(sp)
    mulhu a4,a5,a3
    srli a4,a4,3
    sh1add a4,a4,a4
    slli a4,a4,2
    sub a6,a5,a4
    mulhu a6,a6,a3
    srli a6,a6,2
    addi a6,a6,17
    ori a6,a6,960
.Lencode_all_80:
    lw a5,196(sp)
    lw a4,176(sp)
    slli a5,a5,10
    sw a5,24(a4)
    fence rw, rw
    li a3,131072
    sub a0,a0,a3
    li t3,16
    li a2,16384
    li t1,1
    li a7,262144
.Lencode_all_81:
    lw a5,176(sp)
    add a4,a0,a3
    lw a1,180(sp)
    sw a4,0(a5)
    sw zero,4(a5)
    sw a6,8(a5)
    sw a3,12(a5)
    sw zero,16(a5)
    sw a1,20(a5)
    sw t3,28(a5)
    sw a2,32(a5)
    fence rw, rw
    sw t1,64(a5)
    addi a5,a5,64
.Lencode_all_82:
    lw a4,0(a5)
    bne a4,zero,.Lencode_all_82
    add a3,a3,a2
    bne a3,a7,.Lencode_all_81
    bne s7,zero,.Lencode_all_14
    beq s3,zero,.Lencode_all_77
.Lencode_all_76:
    li a5,-5169152
    lw a5,496(a5)
    lw a4,64(sp)
    sub a5,a5,s0
    add a5,a4,a5
    sw a5,64(sp)
    j .Lencode_all_12
.Lencode_all_42:
    li a5,1081344
    sw a5,8(sp)
    li a5,-5169152
    lw a3,496(a5)
    sw s7,80(sp)
    mv s6,a7
    lw s3,88(sp)
    li s9,0
    li s5,0
    mv s1,a6
    mv s8,t1
    li s0,1
    li a4,45056
    bne s6,zero,.Lencode_all_83
.Lencode_all_84:
    bgtu s1,s9,.Lencode_all_85
.Lencode_all_86:
    li a5,-5169152
    lw a0,496(a5)
    li a5,1
    bgtu s9,a5,.Lencode_all_87
.Lencode_all_88:
    li a5,45056
    li a1,-5169152
    lw a2,496(a1)
    lw a4,296(a5)
    add a4,a0,a4
    sub a4,a4,a3
    sw a4,296(a5)
    lw a4,300(a5)
    add a4,a4,a2
    sub a4,a4,a0
    sw a4,300(a5)
    fence rw, rw
    sw s4,256(a5)
    bgtu s1,s0,.Lencode_all_89
    lw a6,304(a5)
    lw a4,496(a1)
    li a0,1
    add a4,a4,a6
    sub a4,a4,a2
    sw a4,304(a5)
    lw a5,496(a1)
    lw a4,28(sp)
    sub a5,a5,a3
    lw s7,496(a1)
    add a5,a4,a5
    sw a5,28(sp)
    bgtu s9,a0,.Lencode_all_90
    li s2,0
    bgtu s1,s9,.Lencode_all_57
.Lencode_all_62:
    li a4,45056
.Lencode_all_91:
    lw a5,260(a4)
    bgtu s4,a5,.Lencode_all_91
    fence rw, rw
    li a4,45056
.Lencode_all_92:
    lw a5,264(a4)
    bgtu s4,a5,.Lencode_all_92
    fence rw, rw
    li a4,45056
.Lencode_all_93:
    lw a5,268(a4)
    bltu a5,s4,.Lencode_all_93
    fence rw, rw
    li a4,-5169152
    lw a5,496(a4)
    lw a2,496(a4)
    lw a4,40(sp)
    add a5,a5,a4
    sub a5,a5,s7
    li a4,1
    sw a5,40(sp)
    bgtu s9,a4,.Lencode_all_94
.Lencode_all_95:
    bleu s1,s9,.Lencode_all_96
    fence rw, rw
    li a5,45056
    sw s4,288(a5)
.Lencode_all_96:
    li a5,-5169152
    lw a5,496(a5)
    lw a4,44(sp)
    sub a5,a5,a2
    add a5,a4,a5
    sw a5,44(sp)
    lw a5,32(sp)
    bgeu s0,a5,.Lencode_all_64
.Lencode_all_63:
    lw a5,16(sp)
    andi s5,s0,1
    mul a4,a5,s5
    li a5,1081344
    add a5,a4,a5
    sw a5,8(sp)
    addi a5,s0,1
    mv s9,s0
    mv s0,a5
    li a5,-5169152
    lw a3,496(a5)
    addi s4,s4,1
    li a4,45056
    beq s6,zero,.Lencode_all_84
.Lencode_all_83:
    lw a5,256(a4)
    bltu a5,s4,.Lencode_all_83
    fence rw, rw
    li a5,-5169152
    lw s7,496(a5)
    li a5,1
    bgtu s9,a5,.Lencode_all_54
    bgtu s1,s9,.Lencode_all_56
    fence rw, rw
    lw a5,0(sp)
    sw s4,0(a5)
    lw a5,32(sp)
    bltu s0,a5,.Lencode_all_63
    j .Lencode_all_64
.Lencode_all_94:
    lw a4,200(sp)
    li a3,22
    addi a4,a4,516
.Lencode_all_97:
    lw a5,0(a4)
    sub a5,a5,s2
    bleu a5,a3,.Lencode_all_97
    fence rw, rw
    j .Lencode_all_95
.Lencode_all_58:
    lw s5,156(sp)
    andi a5,s9,-8
    add s5,s9,s5
    andi s5,s5,7
    or s5,s5,a5
    lw a5,96(sp)
    add s5,s5,a5
    lw a5,24(sp)
    slli s5,s5,8
    bne a5,zero,.Lencode_all_60
    beq t0,zero,.Lencode_all_98
    li s11,0
    beq s5,zero,.Lencode_all_99
    li a5,45056
    lw a5,440(a5)
    snez s11,a5
.Lencode_all_99:
    lw a5,76(sp)
    slli a7,a5,4
    beq s6,zero,.Lencode_all_100
.Lencode_all_101:
    li a3,808
    addi a5,s6,-1
    mul a5,a5,a3
    lw a3,12(sp)
    mulhu a5,a5,a3
    srli a5,a5,1
    addi a5,a5,216
    slli a5,a5,4
    bgeu a5,a7,.Lencode_all_55
.Lencode_all_102:
    sw s9,124(sp)
    sw s3,132(sp)
    li t4,1048576
    sw s1,92(sp)
    sw s8,112(sp)
    sw s7,116(sp)
    sw s0,120(sp)
    sw s4,128(sp)
    mv s9,a7
    mv s3,a5
    mv a2,s6
.Lencode_all_103:
    srli t0,s3,8
    andi t0,t0,3
    srli a0,s3,13
    sh2add a0,a0,t0
    srli a1,s3,6
    srli t5,s3,4
    srli s0,s3,9
    lw a5,8(sp)
    slli s1,a0,11
    slli s4,a0,6
    andi a1,a1,112
    andi t5,t5,15
    slli s0,s0,10
    andi a0,s3,511
    add a1,a1,t5
    add s0,s0,a0
    add s1,s1,a1
    sh2add s0,s0,a5
    li a5,16384
    sh3add s1,s1,a4
    andi s8,a1,1
    sub s4,s4,s0
    add s7,s1,a5
    li a5,102400
    srli a1,a1,1
    sw s2,136(sp)
    sh2add s6,a1,s5
    add s4,s4,a5
    slli s8,s8,4
    sw a4,140(sp)
    mv s2,a2
.Lencode_all_104:
    add a5,s4,s0
    lw a2,0(a5)
    li t6,0
    beq s5,zero,.Lencode_all_105
    lw a5,0(s6)
    srl a5,a5,s8
    sext.h a5,a5
    sub a2,a2,a5
.Lencode_all_105:
    lw a0,0(s1)
    li a4,1048576
    lw a1,4(s1)
    addi a4,a4,-1
    and a3,a1,a4
    srli t1,a1,20
    add a3,a3,t4
    andi t1,t1,2047
    srli a5,a0,24
    slli a3,a3,8
    addi a6,t1,-1075
    or a3,a3,a5
    add a6,a6,a2
    li a5,8
    sub a7,a5,a6
    slli t5,a0,8
    addi a5,a6,24
    srl t2,t5,a7
    sll a4,a3,a5
    or a4,t2,a4
    andi t2,a4,1
    sll a5,t5,a5
    li t5,-2147483648
    sub t2,t5,t2
    sgtu a5,a5,t2
    add a5,a4,a5
    srl a7,a3,a7
    sltu a4,a5,a4
    srai t3,a1,31
    add a4,a7,a4
    srli t0,a1,31
    sltu a3,a5,t0
    addi a6,a6,23
    xor a4,a4,t3
    xor a5,a5,t3
    li a7,0
    bne s11,zero,.Lencode_all_106
    beq t1,zero,.Lencode_all_107
    li a7,30
    bgtu a6,a7,.Lencode_all_107
    add a7,a5,t0
    add t6,a4,a3
.Lencode_all_106:
    addi a5,s0,2047
    sw a7,0(s0)
    addi s1,s1,1024
    sw t6,1(a5)
    addi s0,s0,4
    bne s1,s7,.Lencode_all_104
    addi s3,s3,16
    mv a2,s2
    lw a4,140(sp)
    lw s2,136(sp)
    bltu s3,s9,.Lencode_all_103
    mv s6,a2
    lw s1,92(sp)
    lw s8,112(sp)
    lw s7,116(sp)
    lw s0,120(sp)
    lw s9,124(sp)
    lw s4,128(sp)
    lw s3,132(sp)
    bne s6,zero,.Lencode_all_55
    j .Lencode_all_62
.Lencode_all_87:
    addi a2,s4,-2
    li a4,45056
.Lencode_all_108:
    lw a5,272(a4)
    bltu a5,a2,.Lencode_all_108
    fence rw, rw
    j .Lencode_all_88
.Lencode_all_89:
    lbu a5,151(sp)
    li a4,12288
    addi a4,a4,-968
    add a5,a5,a4
    lw a4,168(sp)
    slli a5,a5,2
    lw a6,156(sp)
    lw a7,0(a5)
    lbu a1,0(a4)
    lw a5,172(sp)
    add a6,s0,a6
    lw a5,0(a5)
    andi a4,a6,7
    beq a1,zero,.Lencode_all_109
    lw a1,12(sp)
    andi a6,a6,1
    mulhu a1,a5,a1
    srli a0,a1,2
    sh1add a0,a0,a0
    slli a0,a0,1
    sub a0,a5,a0
    srli a1,a1,3
    sh1add a1,a1,a1
    sh1add a1,a1,a0
    sh1add a5,a1,a6
.Lencode_all_109:
    lw a1,160(sp)
    mul a5,s8,a5
    srli a0,s0,3
    add a5,a5,a0
    lbu a1,0(a1)
    slli a5,a5,17
    add a5,a5,a7
    beq a1,zero,.Lencode_all_110
    lw a0,164(sp)
    sh2add a6,a4,sp
    lw t2,12(sp)
    lw a0,0(a0)
    lui a1,%hi(.LkANCHOR0)
    addi a1,a1,%lo(.LkANCHOR0)
    mulhu a4,a0,t2
    lw t0,0(a1)
    lw t6,4(a1)
    lw t5,8(a1)
    lw t4,12(a1)
    lw t3,16(a1)
    lw t1,20(a1)
    lw a7,24(a1)
    srli a4,a4,3
    lw a1,28(a1)
    sh1add a4,a4,a4
    slli a4,a4,2
    sub a4,a0,a4
    sw t0,224(sp)
    mulhu a4,a4,t2
    sw t6,228(sp)
    sw t5,232(sp)
    sw t4,236(sp)
    sw t3,240(sp)
    sw t1,244(sp)
    sw a7,248(sp)
    sw a1,252(sp)
    lw a1,224(a6)
    andi a4,a4,-4
    add a4,a4,a1
.Lencode_all_110:
    srli a0,a4,3
    lw a6,196(sp)
    addi a0,a0,12
    andi a1,a4,3
    srli a4,a4,2
    sh1add a1,a1,a1
    lw a7,176(sp)
    add a1,a1,a0
    andi a4,a4,1
    slli a1,a1,6
    addi a4,a4,17
    slli a6,a6,10
    or a0,a1,a4
    sw a6,24(a7)
    fence rw, rw
    andi a6,s0,1
    slli a6,a6,17
    li a7,131072
    sub a6,a6,a5
    add a6,a6,a7
    li t3,16
    add a7,a5,a7
    li t1,1
.Lencode_all_111:
    lw a4,176(sp)
    lw a1,180(sp)
    sw a5,0(a4)
    sw zero,4(a4)
    sw a0,8(a4)
    add t4,a6,a5
    sw t4,12(a4)
    sw zero,16(a4)
    sw a1,20(a4)
    sw t3,28(a4)
    sw s10,32(a4)
    fence rw, rw
    sw t1,64(a4)
    addi a4,a4,64
.Lencode_all_112:
    lw s2,0(a4)
    bne s2,zero,.Lencode_all_112
    add a5,a5,s10
    bne a5,a7,.Lencode_all_111
    li a4,-5169152
    li a1,45056
    lw a6,304(a1)
    lw a5,496(a4)
    li a0,1
    add a5,a5,a6
    sub a5,a5,a2
    sw a5,304(a1)
    lw a5,496(a4)
    lw s7,496(a4)
    lw a4,28(sp)
    sub a5,a5,a3
    add a5,a4,a5
    sw a5,28(sp)
    bleu s9,a0,.Lencode_all_57
.Lencode_all_90:
    li a5,344064
    neg s11,s5
    and s11,s11,a5
    li a5,393216
    add s11,s11,a5
    lbu a0,151(sp)
    mv a1,s11
    li a2,0
    call fix97
    li a4,45056
.Lencode_all_113:
    lw a5,420(a4)
    bgtu s4,a5,.Lencode_all_113
    fence rw, rw
    li a4,45056
.Lencode_all_114:
    lw a5,424(a4)
    bgtu s4,a5,.Lencode_all_114
    fence rw, rw
    li a4,45056
.Lencode_all_115:
    lw a5,428(a4)
    bltu a5,s4,.Lencode_all_115
    fence rw, rw
    lw a4,160(sp)
    lw a5,200(sp)
    lw a1,156(sp)
    lbu a2,0(a4)
    addi a3,s9,-2
    lw s2,516(a5)
    add a1,a3,a1
    andi a4,a1,7
    beq a2,zero,.Lencode_all_116
    lw a0,164(sp)
    sh2add a6,a4,sp
    lw t2,12(sp)
    lw a0,0(a0)
    lui a2,%hi(.LkANCHOR0)
    addi a2,a2,%lo(.LkANCHOR0)
    mulhu a4,a0,t2
    lw t0,0(a2)
    lw t6,4(a2)
    lw t5,8(a2)
    lw t4,12(a2)
    lw t3,16(a2)
    lw t1,20(a2)
    lw a7,24(a2)
    srli a4,a4,3
    lw a2,28(a2)
    sh1add a4,a4,a4
    slli a4,a4,2
    sub a4,a0,a4
    sw t0,224(sp)
    mulhu a4,a4,t2
    sw t6,228(sp)
    sw t5,232(sp)
    sw t4,236(sp)
    sw t3,240(sp)
    sw t1,244(sp)
    sw a7,248(sp)
    sw a2,252(sp)
    lw a2,224(a6)
    andi a4,a4,-4
    add a4,a4,a2
.Lencode_all_116:
    lw t3,68(sp)
    lw t4,12(sp)
    srli a6,a4,3
    mulhu a2,t3,t4
    lw t1,168(sp)
    srli a7,a2,1
    addi a6,a6,12
    andi a0,a4,3
    andi a2,a2,-2
    sh1add a0,a0,a0
    srli a4,a4,2
    add a2,a2,a7
    add a0,a0,a6
    andi a4,a4,1
    slli a0,a0,6
    addi a6,a4,17
    sub a4,t3,a2
    lbu a2,0(t1)
    lw t1,172(sp)
    or a6,a0,a6
    slli a4,a4,6
    lw a0,0(t1)
    add a7,a6,a4
    beq a2,zero,.Lencode_all_117
    mulhu a4,a0,t4
    andi a1,a1,1
    srli a2,a4,2
    sh1add a2,a2,a2
    slli a2,a2,1
    sub a2,a0,a2
    srli a4,a4,3
    sh1add a4,a4,a4
    sh1add a4,a4,a2
    sh1add a0,a4,a1
.Lencode_all_117:
    lbu a4,151(sp)
    li a1,12288
    lw a2,24(sp)
    addi a1,a1,-1014
    add a4,a4,a1
    sh1add a0,a0,a2
    slli a4,a4,2
    li a2,45056
    lw a4,0(a4)
    lw t1,200(a2)
    srli a2,a3,3
    mul t1,a0,t1
    mv a6,a2
    slli t1,t1,14
    add t1,t1,a4
    li a0,0
    li a4,0
    li t5,18
    li t4,1
    li t3,21
.Lencode_all_118:
    addi a1,a5,2047
    sw s11,1(a1)
    lw t6,204(sp)
    addi a1,a5,2047
    add a4,a6,a4
    sw zero,5(a1)
    slli a4,a4,14
    addi a1,a5,2047
    sw t6,9(a1)
    add a4,a4,t1
    sw a4,13(a1)
    sw zero,17(a1)
    sw a7,21(a1)
    sw t5,29(a1)
    sw s10,33(a1)
    fence rw, rw
    addi a4,a5,2047
    addi a4,a4,65
    sw t4,0(a4)
.Lencode_all_119:
    lw a5,0(a4)
    bne a5,zero,.Lencode_all_119
    lw a4,200(sp)
    addi a0,a0,1
    add a6,a6,s8
    add s11,s11,s10
    mv a5,a4
    beq a0,t3,.Lencode_all_120
    srli a4,s3,3
    j .Lencode_all_118
.Lencode_all_85:
    lw a0,176(sp)
    lw a4,196(sp)
    lw a5,256(a0)
    slli a2,a5,15
    bge a2,zero,.Lencode_all_121
    addi a1,a0,100
    li a2,16
.Lencode_all_122:
    lw a5,0(a1)
    andi a5,a5,255
    bne a5,a2,.Lencode_all_122
.Lencode_all_121:
    addi a0,a0,576
    sh2add a4,a4,a0
.Lencode_all_123:
    lw a5,0(a4)
    bne a5,zero,.Lencode_all_123
    fence rw, rw
    j .Lencode_all_86
.Lencode_all_61:
    call prepare_wide_0
    bne s6,zero,.Lencode_all_55
    j .Lencode_all_62
.Lencode_all_107:
    call slow_quantize
    mv a7,a0
    mv t6,a1
    li t4,1048576
    j .Lencode_all_106
.Lencode_all_120:
    srli a5,a3,6
    add a5,a5,s8
    andi a3,a2,7
    slli a5,a5,4
    add a5,a5,a3
    slli a5,a5,10
    addi a2,a2,1
    add a5,a5,t1
    li a1,1024
    bne s8,a2,.Lencode_all_124
    li a1,8
    sub a1,a1,a3
    slli a1,a1,10
.Lencode_all_124:
    li a3,1474560
    sub a5,a5,a3
    mv t4,a3
    li t3,18
    li t1,1
.Lencode_all_125:
    addi a2,a4,2047
    sw a3,1(a2)
    lw a6,204(sp)
    addi a2,a4,2047
    sw zero,5(a2)
    addi a0,a4,2047
    sw a6,9(a0)
    add a6,a5,a3
    sw a6,13(a0)
    sw zero,17(a0)
    sw a7,21(a0)
    sw t3,29(a0)
    sw a1,33(a0)
    fence rw, rw
    addi a2,a4,2047
    addi a2,a2,65
    sw t1,0(a2)
.Lencode_all_126:
    lw a4,0(a2)
    bne a4,zero,.Lencode_all_126
    beq a3,t4,.Lencode_all_127
    bleu s1,s9,.Lencode_all_62
    j .Lencode_all_57
.Lencode_all_127:
    lw a4,200(sp)
    li a3,1482752
    j .Lencode_all_125
.Lencode_all_59:
    beq t0,zero,.Lencode_all_128
    lw a5,76(sp)
    li s11,0
    slli a7,a5,4
    bne s6,zero,.Lencode_all_101
.Lencode_all_100:
    li a5,0
    j .Lencode_all_102
.Lencode_all_98:
    beq s5,zero,.Lencode_all_128
    li a5,45056
    lw t0,440(a5)
    snez t0,t0
.Lencode_all_128:
    lw a5,76(sp)
    slli a1,a5,4
    beq s6,zero,.Lencode_all_129
    li a5,808
    addi s11,s6,-1
    mul s11,s11,a5
    lw a5,12(sp)
    mulhu s11,s11,a5
    srli s11,s11,1
    addi s11,s11,216
    slli s11,s11,4
    bgeu s11,a1,.Lencode_all_55
.Lencode_all_130:
    li a5,24576
    addi a5,a5,1024
    sw s8,116(sp)
    sw s9,132(sp)
    sw s3,136(sp)
    sw a5,92(sp)
    sw s1,112(sp)
    sw s2,120(sp)
    sw s7,124(sp)
    mv s8,t0
    sw s0,128(sp)
    mv a2,s4
    mv s9,a1
    mv s3,a4
    sw s6,140(sp)
.Lencode_all_131:
    srli a0,s11,8
    andi a0,a0,3
    srli a1,s11,13
    sh2add a1,a1,a0
    srli a0,s11,4
    lw a5,92(sp)
    slli a1,a1,4
    andi a0,a0,15
    add a1,a1,a0
    srli s2,s11,6
    slli s0,a1,7
    andi s2,s2,112
    add a1,a1,a5
    srli s1,s11,9
    lw a5,8(sp)
    add s0,s0,s2
    slli s1,s1,10
    sh3add s0,s0,s3
    slli s4,a1,2
    andi a1,s11,511
    add s1,s1,a1
    mv s6,s3
    sh2add s1,s1,a5
    addi s7,s0,128
    mv s3,a2
.Lencode_all_132:
    lw a2,0(s4)
    srli a4,s2,1
    andi a5,s2,1
    sh2add a4,a4,s5
    slli a5,a5,4
    li t6,0
    beq s5,zero,.Lencode_all_133
    lw a4,0(a4)
    srl a5,a4,a5
    sext.h a5,a5
    add a2,a2,a5
.Lencode_all_133:
    lw a0,0(s0)
    li a4,1048576
    lw a1,4(s0)
    addi a3,a4,-1
    and a3,a1,a3
    srli t1,a1,20
    add a3,a3,a4
    andi t1,t1,2047
    srli a5,a0,24
    slli a3,a3,8
    addi a6,t1,-1075
    or a3,a3,a5
    add a6,a6,a2
    li a5,8
    sub a7,a5,a6
    slli t5,a0,8
    addi a5,a6,24
    srl t2,t5,a7
    sll a4,a3,a5
    or a4,t2,a4
    andi t2,a4,1
    li t4,-2147483648
    sll a5,t5,a5
    sub t2,t4,t2
    sgtu a5,a5,t2
    add a5,a4,a5
    srl a7,a3,a7
    sltu a4,a5,a4
    srai t3,a1,31
    add a4,a7,a4
    srli t0,a1,31
    sltu a3,a5,t0
    addi a6,a6,23
    xor a4,a4,t3
    xor a5,a5,t3
    li a7,0
    bne s8,zero,.Lencode_all_134
    beq t1,zero,.Lencode_all_135
    li a7,30
    bgtu a6,a7,.Lencode_all_135
    add a7,a5,t0
    add t6,a4,a3
.Lencode_all_134:
    addi a5,s1,2047
    sw a7,0(s1)
    addi s0,s0,8
    sw t6,1(a5)
    addi s2,s2,1
    addi s1,s1,4
    bne s0,s7,.Lencode_all_132
    addi s11,s11,16
    mv a2,s3
    mv s3,s6
    bltu s11,s9,.Lencode_all_131
    lw s6,140(sp)
    lw s1,112(sp)
    lw s8,116(sp)
    lw s2,120(sp)
    lw s7,124(sp)
    lw s0,128(sp)
    lw s9,132(sp)
    lw s3,136(sp)
    mv s4,a2
    bne s6,zero,.Lencode_all_55
    j .Lencode_all_62
.Lencode_all_135:
    call slow_quantize
    mv a7,a0
    mv t6,a1
    j .Lencode_all_134
.Lencode_all_40:
    lbu a5,151(sp)
    li a4,12288
    addi a4,a4,-968
    add a5,a5,a4
    lw a4,168(sp)
    slli a5,a5,2
    lw a1,0(a5)
    lbu a3,0(a4)
    lw a2,156(sp)
    lw a4,172(sp)
    andi a5,a2,7
    lw a4,0(a4)
    beq a3,zero,.Lencode_all_136
    lw a3,12(sp)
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
    lw a3,160(sp)
    mul a4,t1,a4
    slli a4,a4,17
    lbu a3,0(a3)
    add a4,a4,a1
    beq a3,zero,.Lencode_all_137
    lw a2,164(sp)
    sh2add a1,a5,sp
    lw s0,12(sp)
    lw a2,0(a2)
    lui a3,%hi(.LkANCHOR0)
    addi a3,a3,%lo(.LkANCHOR0)
    mulhu a5,a2,s0
    lw t2,0(a3)
    lw t0,4(a3)
    lw t6,8(a3)
    lw t5,12(a3)
    lw t4,16(a3)
    lw t3,20(a3)
    lw a0,24(a3)
    srli a5,a5,3
    lw a3,28(a3)
    sh1add a5,a5,a5
    slli a5,a5,2
    sub a5,a2,a5
    sw t2,224(sp)
    mulhu a5,a5,s0
    sw t0,228(sp)
    sw t6,232(sp)
    sw t5,236(sp)
    sw t4,240(sp)
    sw t3,244(sp)
    sw a0,248(sp)
    sw a3,252(sp)
    lw a3,224(a1)
    andi a5,a5,-4
    add a5,a5,a3
.Lencode_all_137:
    srli a2,a5,3
    andi a3,a5,3
    addi a2,a2,12
    sh1add a3,a3,a3
    srli a5,a5,2
    add a1,a3,a2
    andi a5,a5,1
    lw a3,196(sp)
    lw a2,176(sp)
    addi a5,a5,17
    slli a1,a1,6
    or a1,a1,a5
    slli a5,a3,10
    sw a5,24(a2)
    fence rw, rw
    li a2,131072
    sub a4,a4,a2
    li t5,16
    li a0,16384
    li t4,1
    li t3,262144
.Lencode_all_138:
    lw a5,176(sp)
    add a3,a4,a2
    lw t6,180(sp)
    sw a3,0(a5)
    sw zero,4(a5)
    sw a1,8(a5)
    sw a2,12(a5)
    sw zero,16(a5)
    sw t6,20(a5)
    sw t5,28(a5)
    sw a0,32(a5)
    fence rw, rw
    sw t4,64(a5)
    addi a5,a5,64
.Lencode_all_139:
    lw a3,0(a5)
    bne a3,zero,.Lencode_all_139
    add a2,a2,a0
    bne a2,t3,.Lencode_all_138
    j .Lencode_all_41
.Lencode_all_47:
    call vector_encode
    j .Lencode_all_48
.Lencode_all_10:
    li a4,45056
    lw a4,460(a4)
    snez a2,a4
    sw a2,24(sp)
    beq s5,zero,.Lencode_all_11
    bne s7,zero,.Lencode_all_13
    sw s6,24(sp)
    lw a5,16(sp)
    bne a4,zero,.Lencode_all_37
    j .Lencode_all_12
.Lencode_all_50:
    beq s5,zero,.Lencode_all_24
    fence rw, rw
    lw a5,0(sp)
    lw a4,16(sp)
    sw s8,0(a5)
    lw a5,36(sp)
    addi a5,a5,1
    add a5,a5,a4
    beq s3,zero,.Lencode_all_37
    j .Lencode_all_36
.Lencode_all_129:
    li s11,0
    j .Lencode_all_130
.Lencode_all_65:
    lw a5,176(sp)
    lw t3,52(sp)
    addi a3,a5,2047
    li a1,45056
    li a0,102400
    lw a2,516(a5)
    lw a7,180(sp)
    lw t1,232(a1)
    sw a0,1(a3)
    srli a1,t3,3
    mv a0,a3
    sw zero,5(a3)
    andi a4,t3,3
    srli a3,t3,2
    sh1add a4,a4,a4
    slli a1,a1,10
    sw a7,9(a0)
    add a1,a1,t1
    addi a4,a4,12
    andi a3,a3,1
    sw a1,13(a0)
    addi a3,a3,17
    slli a4,a4,6
    sw zero,17(a0)
    or a4,a4,a3
    sw a4,21(a0)
    li a1,18
    sw a1,29(a0)
    li a3,1024
    sw a3,33(a0)
    fence rw, rw
    addi a5,a5,2047
    addi a5,a5,65
    li a4,1
    sw a4,0(a5)
.Lencode_all_140:
    lw a4,0(a5)
    bne a4,zero,.Lencode_all_140
    lw a5,176(sp)
    addi a5,a5,516
.Lencode_all_141:
    lw a4,0(a5)
    beq a2,a4,.Lencode_all_141
    fence rw, rw
    j .Lencode_all_66
.Lencode_all_11:
    lw a4,24(sp)
    mv a0,a3
    xori s3,a4,1
    andi s3,s3,0xff
    mv a2,a3
    addi a1,sp,152
    li s4,0
    j .Lencode_all_78
.Lencode_all_36:
    sw a5,16(sp)
    j .Lencode_all_12
.Lencode_all_70:
    lw ra,316(sp)
    lw s0,312(sp)
    lw s1,308(sp)
    lw s2,304(sp)
    lw s3,300(sp)
    lw s4,296(sp)
    lw s5,292(sp)
    lw s6,288(sp)
    lw s7,284(sp)
    lw s8,280(sp)
    lw s9,276(sp)
    lw s10,272(sp)
    lw s11,268(sp)
    addi sp,sp,320
    jr ra
.Lencode_all_6:
    addi a5,s4,1
    li a4,45056
.Lencode_all_142:
    lw a3,276(a4)
    bgtu a5,a3,.Lencode_all_142
    fence rw, rw
    beq s11,zero,.Lencode_all_70
    lw a4,444(a4)
    beq a4,zero,.Lencode_all_70
    mv s4,a5
    li s11,0
    j .Lencode_all_5
.Lencode_all_1:
    addi a0,sp,176
    call propose_shifts
    addi a5,a0,1
    fence rw, rw
    li a4,45056
    sw a5,436(a4)
    j .Lencode_all_3
    .size encode_all, .-encode_all
