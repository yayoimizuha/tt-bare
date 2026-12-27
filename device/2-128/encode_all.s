    .section .text.encode_all,"ax",@progbits
    .align 2
    .type encode_all, @function
encode_all:
    li a5,-5169152
    lw a5,496(a5)
    addi sp,sp,-320
    li a4,45056
    lw a3,8(a4)
    sw a5,108(sp)
    lw a2,204(a4)
    lw a5,208(a4)
    lw a1,16(a4)
    sh2add a2,a2,a2
    lw a7,20(a4)
    sh1add a5,a5,a5
    slli a4,a5,2
    sh1add a4,a2,a4
    li a6,-5111808
    sw a4,72(sp)
    slli a4,a2,1
    addi a5,a1,2
    sw a6,176(sp)
    sw a4,132(sp)
    sw ra,316(sp)
    sw a7,88(sp)
    sw a3,148(sp)
    li a6,6
    sw a0,36(sp)
    slli a5,a5,6
    addi a4,a7,1
    bleu a7,a6,.Lencode_all_0
    addi a4,a7,3
.Lencode_all_0:
    or a5,a5,a4
    sw a5,180(sp)
    sw a5,204(sp)
    lw a5,88(sp)
    li a0,12
    li a2,1
    li a4,-5046272
    sw a5,192(sp)
    lw a5,36(sp)
    sw a1,188(sp)
    sw a0,184(sp)
    sw a2,196(sp)
    sw a4,200(sp)
    bne a5,zero,.Lencode_all_1
    sw s0,312(sp)
    li a5,1376256
    li a4,1392640
.Lencode_all_2:
    sw zero,0(a5)
    addi a5,a5,4
    bne a5,a4,.Lencode_all_2
    li a5,45056
    lw a5,216(a5)
    lw a4,72(sp)
    sw a5,52(sp)
    bleu a4,a5,.Lencode_all_3
.Lencode_all_4:
    lw t3,36(sp)
    li a0,-858992640
    addi a0,a0,-819
    slli a5,t3,7
    mulhu a4,a5,a0
    li a1,12288
    addi a5,a5,128
    addi a6,a1,-960
    mulhu a5,a5,a0
    addi a2,t3,-1
    li a7,808
    li t1,-1431654400
    mul a2,a2,a7
    addi t1,t1,-1365
    li a7,102400
    mulhu a2,a2,t1
    add a6,t3,a6
    srli a5,a5,2
    srli t3,a4,2
    andi a4,a4,-4
    li a0,106496
    sw t1,56(sp)
    sw a5,40(sp)
    addi t1,a7,512
    add a5,a4,a7
    addi a0,a0,-2048
    sw a5,128(sp)
    add a5,a4,t1
    addi a1,a1,640
    sw a5,124(sp)
    add a5,a4,a0
    slli a6,a6,2
    sw a5,120(sp)
    add a5,t3,a1
    sw a5,140(sp)
    addi a5,a6,160
    sw a5,116(sp)
    slli a5,t3,10
    sw a5,80(sp)
    srli a5,a2,1
    sw a5,104(sp)
    addi a5,a3,7
    sw s1,308(sp)
    sw s2,304(sp)
    sw s3,300(sp)
    sw s4,296(sp)
    sw s5,292(sp)
    sw s6,288(sp)
    sw s7,284(sp)
    sw s8,280(sp)
    sw s9,276(sp)
    sw s10,272(sp)
    sw s11,268(sp)
    sw t3,84(sp)
    sw a6,76(sp)
    sw a5,136(sp)
    sw zero,44(sp)
    sw zero,64(sp)
    sw zero,60(sp)
    sw zero,48(sp)
    sw zero,68(sp)
.Lencode_all_5:
    lw a4,52(sp)
    lw a1,132(sp)
    mv a2,a4
    sgtu a5,a1,a4
    seqz a5,a5
    sb a5,147(sp)
    mv a5,a4
    bgtu a1,a4,.Lencode_all_6
    lw a5,56(sp)
    sub a2,a4,a1
    mulhu a5,a2,a5
    srli a4,a5,2
    sh1add a4,a4,a4
    slli a4,a4,1
    sub a4,a2,a4
    srli a5,a5,3
    sh1add a5,a5,a5
    sh1add a5,a5,a4
    slli a5,a5,1
.Lencode_all_6:
    li a4,-5169152
    lw a4,496(a4)
    sw a5,156(sp)
    addi a5,sp,147
    sw a5,160(sp)
    addi a5,sp,152
    sw a5,164(sp)
    addi a5,sp,147
    sw a5,168(sp)
    addi a5,sp,152
    sw a5,172(sp)
    slli a5,a3,3
    sw a5,24(sp)
    lw a5,36(sp)
    sw a4,112(sp)
    sw a2,152(sp)
    beq a5,zero,.Lencode_all_7
    lw a5,24(sp)
    beq a5,zero,.Lencode_all_8
.Lencode_all_9:
    lw a5,44(sp)
    addi a5,a5,1
    sw a5,12(sp)
    lw a5,36(sp)
    bne a5,zero,.Lencode_all_10
    li a5,1
    sw a5,32(sp)
    lw a5,80(sp)
    sw zero,20(sp)
    addi a4,a5,1028
    sw a4,96(sp)
    addi a4,a5,4
    addi a5,a5,1024
    sw a4,100(sp)
    sw a5,92(sp)
.Lencode_all_11:
    lw a3,176(sp)
    lw a4,196(sp)
    lw a5,256(a3)
    slli a2,a5,15
    bge a2,zero,.Lencode_all_12
    addi a1,a3,100
    li a2,16
.Lencode_all_13:
    lw a5,0(a1)
    andi a5,a5,255
    bne a5,a2,.Lencode_all_13
.Lencode_all_12:
    addi a3,a3,576
    sh2add a4,a4,a3
.Lencode_all_14:
    lw a5,0(a4)
    bne a5,zero,.Lencode_all_14
    fence rw, rw
    fence rw, rw
    lw a4,12(sp)
    li a5,45056
    sw a4,256(a5)
    lw a4,24(sp)
    lw a5,32(sp)
    bleu a4,a5,.Lencode_all_15
    andi a6,a5,7
    addi a4,sp,160
    addi a3,sp,176
    addi a2,sp,148
    addi a1,sp,168
    addi a0,sp,147
    call encode_panel
.Lencode_all_15:
    lw a5,20(sp)
    andi s3,a5,1
    addi s3,s3,1
    slli s3,s3,17
.Lencode_all_16:
    lw a5,96(sp)
    li t0,-2147483648
    add s2,a5,s3
    lw a5,80(sp)
    lw s9,120(sp)
    add a5,s3,a5
    sw a5,16(sp)
    lw a5,100(sp)
    lw s7,124(sp)
    add s4,a5,s3
    lw a5,92(sp)
    lw s6,128(sp)
    add s3,a5,s3
    lw a5,140(sp)
    addi t0,t0,-1
    slli s8,a5,3
    lw a5,84(sp)
    li t2,10
    sw a5,28(sp)
.Lencode_all_17:
    sub a5,s2,s4
    addi a5,a5,-8
    srli a5,a5,3
    addi a5,a5,1
    andi a5,a5,7
    mv a2,s4
    li a1,0
    beq a5,zero,.Lencode_all_18
    li a4,1
    beq a5,a4,.Lencode_all_19
    li a4,2
    beq a5,a4,.Lencode_all_20
    li a4,3
    beq a5,a4,.Lencode_all_21
    li a4,4
    beq a5,a4,.Lencode_all_22
    li a4,5
    beq a5,a4,.Lencode_all_23
    li a4,6
    beq a5,a4,.Lencode_all_24
    lw a4,0(s4)
    addi a2,s4,8
    and a5,a4,t0
    maxu a1,a5,zero
.Lencode_all_24:
    lw a4,0(a2)
    addi a2,a2,8
    and a5,a4,t0
    maxu a1,a1,a5
.Lencode_all_23:
    lw a4,0(a2)
    addi a2,a2,8
    and a5,a4,t0
    maxu a1,a1,a5
.Lencode_all_22:
    lw a4,0(a2)
    addi a2,a2,8
    and a5,a4,t0
    maxu a1,a1,a5
.Lencode_all_21:
    lw a4,0(a2)
    addi a2,a2,8
    and a5,a4,t0
    maxu a1,a1,a5
.Lencode_all_20:
    lw a4,0(a2)
    addi a2,a2,8
    and a5,a4,t0
    maxu a1,a1,a5
.Lencode_all_19:
    lw a4,0(a2)
    addi a2,a2,8
    and a5,a4,t0
    mv a3,a1
    maxu a1,a1,a5
    beq a2,s2,.Lencode_all_25
.Lencode_all_18:
    lw a4,0(a2)
    addi a3,a2,8
    and a5,a4,t0
    lw a4,8(a2)
    maxu a1,a1,a5
    and a5,a4,t0
    lw a4,16(a2)
    maxu a1,a1,a5
    addi a2,a3,56
    and a5,a4,t0
    lw a4,16(a3)
    maxu a1,a1,a5
    and a5,a4,t0
    lw a4,24(a3)
    maxu a1,a1,a5
    and a5,a4,t0
    lw a4,32(a3)
    maxu a1,a1,a5
    and a5,a4,t0
    lw a4,40(a3)
    maxu a1,a1,a5
    and a5,a4,t0
    lw a4,48(a3)
    maxu a1,a1,a5
    mv a3,a1
    and a5,a4,t0
    maxu a1,a1,a5
    bne a2,s2,.Lencode_all_18
.Lencode_all_25:
    srli s10,a1,20
    bne s10,zero,.Lencode_all_26
    lw a4,20(sp)
    bne a4,zero,.Lencode_all_27
    or a3,a5,a3
    beq a3,zero,.Lencode_all_28
.Lencode_all_29:
    li t3,12
    li s5,1
.Lencode_all_30:
    li t4,1048576
    addi t1,t4,-1
    mv a2,s4
    li a0,0
    li a6,0
    addi a7,s5,10
.Lencode_all_31:
    lw a5,0(a2)
    mv a4,a7
    srli a3,a5,20
    andi a3,a3,2047
    addi a2,a2,8
    and a5,a5,t1
    beq a3,zero,.Lencode_all_32
    sub a4,t3,a3
    or a5,a5,t4
.Lencode_all_32:
    srl a4,a5,a4
    addi a5,a4,1
    mul a5,a5,a5
    add a0,a0,a4
    add a6,a6,a5
    bne a2,s2,.Lencode_all_31
.Lencode_all_33:
    lw a5,20(sp)
    mv s0,a6
    li s1,0
    beq a5,zero,.Lencode_all_34
    lw a3,0(s6)
    ble a3,s5,.Lencode_all_35
    lw a6,0(s8)
    sub t4,a3,s5
    lw a7,4(s8)
    slli a5,t4,1
    li a4,63
    bgt a5,a4,.Lencode_all_36
    addi t3,a5,-32
    blt t3,zero,.Lencode_all_37
    li a4,-1
    sll t1,a4,t3
    li a4,0
.Lencode_all_38:
    andn a2,s0,a4
    andn a4,s1,t1
    or a4,a2,a4
    snez t1,a4
    blt t3,zero,.Lencode_all_39
    srl a2,s1,t3
    li a5,0
.Lencode_all_40:
    add a4,a2,a6
    sltu a6,a4,a2
    add a7,a5,a7
    add a2,t1,a4
    lw t3,0(s9)
    add a7,a6,a7
    mv a4,a2
    sltu a6,a2,t1
    srl a2,a0,t4
    add a5,a6,a7
    add a0,a2,t3
.Lencode_all_41:
    mv s5,a3
.Lencode_all_42:
    sw a4,0(s8)
    sw a5,4(s8)
    lw a3,24(sp)
    lw a2,32(sp)
    sw a0,0(s9)
    bne a3,a2,.Lencode_all_43
    clz a3,a4
    addi a3,a3,32
    beq a5,zero,.Lencode_all_44
    clz a3,a5
.Lencode_all_44:
    srai a3,a3,1
    addi a2,a3,-12
    slli a2,a2,1
    addi a1,a2,-32
    blt a1,zero,.Lencode_all_45
    sll a1,a4,a1
    li a4,0
.Lencode_all_46:
    li a5,120
    bgtu a1,a5,.Lencode_all_47
    bne a1,a5,.Lencode_all_48
    bne a4,zero,.Lencode_all_47
.Lencode_all_48:
    addi a3,a3,29
.Lencode_all_49:
    li a5,45056
    sub a3,a3,s5
    lw a5,8(a5)
    addi s5,a3,1032
    li a1,0
.Lencode_all_43:
    lw a4,16(sp)
    lw a5,28(sp)
    addi a4,a4,1024
    sw a1,0(s7)
    addi a5,a5,1
    sw a4,16(sp)
    lw a4,40(sp)
    sw s5,0(s6)
    sw a5,28(sp)
    addi s6,s6,4
    addi s7,s7,4
    addi s8,s8,8
    addi s9,s9,4
    addi s2,s2,1024
    addi s4,s4,1024
    addi s3,s3,1024
    bgtu a4,a5,.Lencode_all_17
    lw a5,36(sp)
    beq a5,zero,.Lencode_all_50
    fence rw, rw
    lw a5,76(sp)
    lw a4,12(sp)
    sw a4,0(a5)
    lw a4,24(sp)
    lw a5,32(sp)
    bleu a4,a5,.Lencode_all_51
    lw a4,44(sp)
    addi a5,a5,1
    add a4,a4,a5
    sw a4,12(sp)
.Lencode_all_52:
    li a3,45056
.Lencode_all_53:
    lw a4,256(a3)
    lw a2,12(sp)
    bltu a4,a2,.Lencode_all_53
    fence rw, rw
    lw a4,84(sp)
    lw a2,40(sp)
    bgeu a4,a2,.Lencode_all_54
    lw a4,32(sp)
    sw a5,32(sp)
    andi s3,a4,1
    sw a4,20(sp)
    lw a4,80(sp)
    addi s3,s3,1
    addi a5,a4,4
    addi a3,a4,1028
    sw a5,100(sp)
    addi a5,a4,1024
    slli s3,s3,17
    sw a3,96(sp)
    sw a5,92(sp)
    j .Lencode_all_16
.Lencode_all_1:
    li a5,45056
    lw a5,216(a5)
    lw a4,72(sp)
    sw a5,52(sp)
    bleu a4,a5,.Lencode_all_55
    sw s0,312(sp)
    j .Lencode_all_4
.Lencode_all_56:
    lw a5,36(sp)
    beq a5,zero,.Lencode_all_57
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
.Lencode_all_55:
    li a5,45056
.Lencode_all_58:
    lw a4,276(a5)
    beq a4,zero,.Lencode_all_58
    fence rw, rw
    lw ra,316(sp)
    addi sp,sp,320
    jr ra
.Lencode_all_47:
    addi a3,a3,28
    j .Lencode_all_49
.Lencode_all_34:
    sw a6,0(s8)
    sw s1,4(s8)
    sw a0,0(s9)
    j .Lencode_all_43
.Lencode_all_26:
    lw a5,20(sp)
    mv s5,s10
    beq a5,zero,.Lencode_all_59
    lw a5,0(s7)
    or a1,a1,a5
.Lencode_all_59:
    ble s10,t2,.Lencode_all_60
    sub a5,s2,s4
    addi a5,a5,-8
    srli a5,a5,3
    addi a5,a5,1
    andi a5,a5,3
    mv a7,s4
    li a0,0
    li a6,0
    beq a5,zero,.Lencode_all_61
    li a4,1
    beq a5,a4,.Lencode_all_62
    li a4,2
    beq a5,a4,.Lencode_all_63
    lw a2,0(s4)
    addi a7,s4,8
    slli a3,a2,1
    srli t5,a2,11
    srli t4,a3,21
    andi t3,t5,511
    sub a5,s10,t4
    addi t1,t3,512
    minu a5,a5,t2
    srl a4,t1,a5
    addi a3,a4,1
    mul a6,a3,a3
    mv a0,a4
.Lencode_all_63:
    lw a2,0(a7)
    addi a7,a7,8
    slli a3,a2,1
    srli t5,a2,11
    srli t4,a3,21
    andi t3,t5,511
    sub a5,s10,t4
    addi t1,t3,512
    minu a5,a5,t2
    srl a4,t1,a5
    addi a3,a4,1
    mul t6,a3,a3
    add a0,a0,a4
    add a6,a6,t6
.Lencode_all_62:
    lw a2,0(a7)
    addi a7,a7,8
    slli a3,a2,1
    srli t5,a2,11
    srli t4,a3,21
    andi t3,t5,511
    sub a5,s10,t4
    addi t1,t3,512
    minu a5,a5,t2
    srl a4,t1,a5
    addi a3,a4,1
    mul t6,a3,a3
    add a0,a0,a4
    add a6,a6,t6
    beq s2,a7,.Lencode_all_33
.Lencode_all_61:
    lw a2,0(a7)
    addi s11,a7,8
    slli a3,a2,1
    srli t5,a2,11
    lw a2,8(a7)
    srli t4,a3,21
    andi t3,t5,511
    slli a3,a2,1
    srli t5,a2,11
    sub a5,s10,t4
    lw a2,16(a7)
    minu a5,a5,t2
    addi t1,t3,512
    srli t4,a3,21
    srl a4,t1,a5
    andi t3,t5,511
    slli a3,a2,1
    srli t5,a2,11
    sub a5,s10,t4
    lw a2,16(s11)
    minu a5,a5,t2
    addi t1,t3,512
    srli t4,a3,21
    addi a3,a4,1
    andi t3,t5,511
    mul t6,a3,a3
    add a0,a0,a4
    slli a3,a2,1
    srl a4,t1,a5
    srli t5,a2,11
    sub a5,s10,t4
    addi t1,t3,512
    minu a5,a5,t2
    srli t4,a3,21
    andi t3,t5,511
    addi a3,a4,1
    add a0,a0,a4
    srl a4,t1,a5
    sub a5,s10,t4
    addi t1,t3,512
    minu a5,a5,t2
    add a6,a6,t6
    mul t6,a3,a3
    add a0,a0,a4
    addi a3,a4,1
    srl a4,t1,a5
    add a6,a6,t6
    mul t6,a3,a3
    addi a3,a4,1
    add a6,a6,t6
    mul t6,a3,a3
    addi a7,s11,24
    add a0,a0,a4
    add a6,a6,t6
    bne s2,a7,.Lencode_all_61
    j .Lencode_all_33
.Lencode_all_27:
    lw a3,0(s7)
    or a3,a1,a3
    bne a3,zero,.Lencode_all_64
.Lencode_all_28:
    lw a5,16(sp)
.Lencode_all_65:
    lw a4,0(a5)
    addi a5,a5,8
    or a3,a3,a4
    bne s3,a5,.Lencode_all_65
    li s5,1
.Lencode_all_66:
    mv a1,a3
    addi t3,s5,11
    j .Lencode_all_30
.Lencode_all_35:
    lw a6,0(s8)
    sub t1,s5,a3
    lw a7,4(s8)
    slli a5,t1,1
    li a4,63
    bgt a5,a4,.Lencode_all_67
    addi a2,a5,-32
    srl a3,a7,a2
    li a4,0
    bge a2,zero,.Lencode_all_68
    li a3,31
    sub a3,a3,a5
    slli a4,a7,1
    sll a4,a4,a3
    srl a3,a6,a5
    add a3,a4,a3
    srl a4,a7,a5
.Lencode_all_68:
    add t3,a3,s0
    add t4,a4,s1
    sltu a4,t3,a3
    add t4,a4,t4
    blt a2,zero,.Lencode_all_69
    li a5,-1
    sll a2,a5,a2
    li a4,0
.Lencode_all_70:
    andn a4,a6,a4
    andn a5,a7,a2
    or a5,a4,a5
    snez a3,a5
    lw a6,0(s9)
    add a2,a3,t3
    sltu a7,a2,a3
    srl a3,a6,t1
    mv a4,a2
    add a5,a7,t4
    add a0,a0,a3
    j .Lencode_all_42
.Lencode_all_64:
    mv a1,a3
    j .Lencode_all_29
.Lencode_all_45:
    li a1,31
    srli a0,a4,1
    sub a1,a1,a2
    srl a0,a0,a1
    sll a1,a5,a2
    add a1,a0,a1
    sll a4,a4,a2
    j .Lencode_all_46
.Lencode_all_36:
    snez a5,s0
    add a0,a6,a5
    sltu a2,a0,a6
    mv a4,a0
    add a5,a2,a7
    lw a0,0(s9)
    j .Lencode_all_41
.Lencode_all_67:
    or a3,a6,a7
    snez a3,a3
    add a2,a3,s0
    mv a4,a2
    sltu a5,a2,a3
    j .Lencode_all_42
.Lencode_all_39:
    li a2,31
    sub a2,a2,a5
    slli a4,s1,1
    sll a4,a4,a2
    srl a2,s0,a5
    add a2,a4,a2
    srl a5,s1,a5
    j .Lencode_all_40
.Lencode_all_37:
    li a4,31
    li a2,-2147483648
    sub a4,a4,a5
    addi a2,a2,-1
    srl a2,a2,a4
    li a4,-1
    sll t1,a4,a5
    add t1,a2,t1
    sll a4,a4,a5
    j .Lencode_all_38
.Lencode_all_69:
    li a4,31
    li a3,-2147483648
    sub a4,a4,a5
    addi a3,a3,-1
    srl a3,a3,a4
    li a4,-1
    sll a2,a4,a5
    add a2,a3,a2
    sll a4,a4,a5
    j .Lencode_all_70
.Lencode_all_50:
    li a5,45056
    addi a4,a5,260
    addi a3,a5,276
.Lencode_all_71:
    lw a5,0(a4)
    lw a2,12(sp)
    bltu a5,a2,.Lencode_all_71
    fence rw, rw
    addi a4,a4,4
    bne a4,a3,.Lencode_all_71
    lw a5,24(sp)
    lw a4,32(sp)
    bleu a5,a4,.Lencode_all_72
    lw a4,32(sp)
    addi a5,a4,1
    sw a4,20(sp)
    lw a4,44(sp)
    sw a5,32(sp)
    add a4,a5,a4
    sw a4,12(sp)
    j .Lencode_all_11
.Lencode_all_54:
    fence rw, rw
    lw a4,76(sp)
    lw a2,12(sp)
    sw a2,0(a4)
    lw a2,24(sp)
    addi a4,a5,1
    bleu a2,a5,.Lencode_all_73
    sw a5,32(sp)
    lw a5,44(sp)
    add a5,a5,a4
    sw a5,12(sp)
    mv a5,a4
    j .Lencode_all_53
.Lencode_all_73:
    lw a5,36(sp)
    bne a5,zero,.Lencode_all_51
.Lencode_all_72:
    addi s5,sp,160
    addi s4,sp,176
    addi s3,sp,148
    addi s2,sp,168
.Lencode_all_74:
    lw a5,176(sp)
    lw a7,52(sp)
    addi a2,a5,2047
    li a3,45056
    li a1,102400
    lw t1,516(a5)
    lw a0,180(sp)
    lw a6,232(a3)
    sw a1,1(a2)
    srli a3,a7,3
    sw zero,5(a2)
    andi a4,a7,3
    srli a1,a7,2
    sh1add a4,a4,a4
    slli a3,a3,10
    sw a0,9(a2)
    add a3,a3,a6
    addi a4,a4,12
    andi a1,a1,1
    sw a3,13(a2)
    addi a1,a1,17
    slli a4,a4,6
    sw zero,17(a2)
    or a4,a4,a1
    mv a0,a2
    sw a4,21(a2)
    li a2,18
    sw a2,29(a0)
    li a3,1024
    sw a3,33(a0)
    fence rw, rw
    addi a5,a5,2047
    addi a5,a5,65
    li a4,1
    sw a4,0(a5)
.Lencode_all_75:
    lw a4,0(a5)
    bne a4,zero,.Lencode_all_75
    lw a5,176(sp)
    addi a5,a5,516
.Lencode_all_76:
    lw a4,0(a5)
    beq t1,a4,.Lencode_all_76
    fence rw, rw
    li a5,-5169152
    lw a5,496(a5)
    lw a0,112(sp)
    lw a6,156(sp)
    sub a5,a5,a0
    lw a0,60(sp)
    mv a4,s5
    add a5,a0,a5
    sw a5,60(sp)
    mv a3,s4
    mv a2,s3
    mv a1,s2
    andi a6,a6,7
    addi a0,sp,147
    li a5,0
    call encode_panel
.Lencode_all_51:
    lw a5,12(sp)
    sw a5,44(sp)
.Lencode_all_8:
    lw a4,24(sp)
    li a5,4
    addi s11,a4,2
    lw a4,44(sp)
    addi s2,a4,1
    lw a4,36(sp)
    bne a4,a5,.Lencode_all_77
    lw a3,24(sp)
    li a0,1114112
    li a4,0
    mv s7,a0
    li s3,1
    li a5,0
    li s4,45056
    li s5,-5169152
    li s6,344064
    li s9,393216
    bgtu a3,a4,.Lencode_all_78
.Lencode_all_79:
    bgeu s3,s11,.Lencode_all_80
.Lencode_all_81:
    andi a5,s3,1
    lw a3,24(sp)
    slli a0,a5,17
    mv a4,s3
    addi s2,s2,1
    add a0,a0,s7
    addi s3,s3,1
    bleu a3,a4,.Lencode_all_79
.Lencode_all_78:
    lw a4,288(s4)
    bltu a4,s2,.Lencode_all_78
    fence rw, rw
    neg a5,a5
    and a1,a5,s6
    lbu a4,147(sp)
    li a3,16384
    add a1,a1,s9
    mv a2,a3
    lw s8,496(s5)
    call vector_encode
    lw a4,292(s4)
    lw a5,496(s5)
    add a5,a5,a4
    sub a5,a5,s8
    sw a5,292(s4)
    fence rw, rw
    sw s2,272(s4)
    bltu s3,s11,.Lencode_all_81
.Lencode_all_80:
    lw a5,52(sp)
    lw a4,72(sp)
    addi a5,a5,120
    sw a5,52(sp)
    bleu a4,a5,.Lencode_all_56
    lw a5,44(sp)
    lw a3,148(sp)
    add a5,a5,s11
    sw a5,44(sp)
    j .Lencode_all_5
.Lencode_all_77:
    li a5,-5169152
    lw a7,496(a5)
    lw a5,36(sp)
    li s8,1
    li s7,0
    li s10,1114112
    li s4,0
    li s3,0
    li a4,45056
    bne a5,zero,.Lencode_all_82
.Lencode_all_83:
    lw a5,24(sp)
    bgtu a5,s7,.Lencode_all_84
.Lencode_all_85:
    li a5,-5169152
    lw a4,496(a5)
    li a5,1
    bgtu s7,a5,.Lencode_all_86
.Lencode_all_87:
    li s5,45056
    li s6,-5169152
    lw s9,496(s6)
    lw a5,296(s5)
    add a5,a4,a5
    sub a5,a5,a7
    sw a5,296(s5)
    lw a5,300(s5)
    add a5,a5,s9
    sub a5,a5,a4
    sw a5,300(s5)
    fence rw, rw
    lw a5,24(sp)
    sw s2,256(s5)
    bgtu a5,s8,.Lencode_all_88
    lw a3,304(s5)
    lw a5,496(s6)
    li a4,1
    add a5,a5,a3
    sub a5,a5,s9
    sw a5,304(s5)
    lw a5,496(s6)
    lw a3,496(s6)
    sub a5,a5,a7
    sw a3,12(sp)
    lw a3,48(sp)
    add a5,a3,a5
    sw a5,48(sp)
    bgtu s7,a4,.Lencode_all_89
    lw a5,24(sp)
    li s9,0
    bgtu a5,s7,.Lencode_all_90
.Lencode_all_91:
    li a4,45056
.Lencode_all_92:
    lw a5,260(a4)
    bgtu s2,a5,.Lencode_all_92
    fence rw, rw
    li a4,45056
.Lencode_all_93:
    lw a5,264(a4)
    bgtu s2,a5,.Lencode_all_93
    fence rw, rw
    li a4,45056
.Lencode_all_94:
    lw a5,268(a4)
    bltu a5,s2,.Lencode_all_94
    fence rw, rw
    li a4,-5169152
    lw a5,496(a4)
    lw a3,496(a4)
    lw a4,64(sp)
    lw a2,12(sp)
    add a5,a5,a4
    sub a5,a5,a2
    li a4,1
    sw a5,64(sp)
    bgtu s7,a4,.Lencode_all_95
.Lencode_all_96:
    lw a5,24(sp)
    bleu a5,s7,.Lencode_all_97
    fence rw, rw
    li a5,45056
    sw s2,288(a5)
.Lencode_all_97:
    li a5,-5169152
    lw a5,496(a5)
    lw a4,68(sp)
    sub a5,a5,a3
    add a5,a4,a5
    sw a5,68(sp)
    bgeu s8,s11,.Lencode_all_80
.Lencode_all_98:
    andi s4,s8,1
    li a5,1114112
    slli s3,s4,17
    add s10,s3,a5
    addi a5,s8,1
    mv s7,s8
    mv s8,a5
    li a5,-5169152
    lw a7,496(a5)
    lw a5,36(sp)
    addi s2,s2,1
    li a4,45056
    beq a5,zero,.Lencode_all_83
.Lencode_all_82:
    lw a5,256(a4)
    bltu a5,s2,.Lencode_all_82
    fence rw, rw
    li a5,-5169152
    lw a5,496(a5)
    sw a5,12(sp)
    li a5,1
    bgtu s7,a5,.Lencode_all_99
    lw a5,24(sp)
    bleu a5,s7,.Lencode_all_100
    lbu a5,147(sp)
    beq a5,zero,.Lencode_all_101
    li a5,131072
    add s3,s3,a5
.Lencode_all_102:
    lw a5,36(sp)
    li a4,808
    mul a5,a5,a4
    lw a4,104(sp)
    addi s4,a4,216
    lw a4,56(sp)
    slli s4,s4,4
    mulhu a5,a5,a4
    srli a5,a5,1
    addi a5,a5,216
    slli t6,a5,4
    bleu t6,s4,.Lencode_all_100
    li s9,0
.Lencode_all_103:
    li t0,1048576
.Lencode_all_104:
    srli a4,s4,8
    srli a2,s4,4
    andi a4,a4,3
    srli a3,s4,6
    srli a5,s4,13
    sh2add a5,a5,a4
    srli a1,s4,9
    andi a4,a2,15
    andi a3,a3,112
    slli a0,a5,11
    slli a6,a5,6
    slli a1,a1,10
    andi a2,s4,511
    add a5,a3,a4
    add a5,a5,a0
    add a1,a1,a2
    sh3add s5,a5,s3
    sh2add s6,a1,s10
    li a5,102400
    sub a6,a6,s6
    add t2,a6,a5
    li a5,16384
    add a5,s5,a5
    sw a5,16(sp)
    j .Lencode_all_105
.Lencode_all_106:
    add a5,a5,t5
    li a3,8
    addi a2,a5,24
    sub t1,a3,a5
    sll a7,a4,a2
    srl a3,a6,t1
    or a3,a3,a7
    andi a7,a3,1
    sll a6,a6,a2
    li a2,-2147483648
    sub a2,a2,a7
    sgtu a2,a6,a2
    add a2,a3,a2
    sltu a3,a2,a3
    srl a4,a4,t1
    add a4,a4,a3
    addi a5,a5,23
    li a3,30
    xor a4,a4,t3
    bgtu a5,a3,.Lencode_all_107
    xor a5,a2,t3
    add a5,a5,t4
    sltu a2,a2,t4
    sw a5,0(s6)
    add a2,a4,a2
    lw a5,16(sp)
    addi a4,s6,2047
    addi s5,s5,1024
    sw a2,1(a4)
    addi s6,s6,4
    beq s5,a5,.Lencode_all_108
.Lencode_all_105:
    add a5,t2,s6
    lw t5,0(a5)
    li a4,1048576
    lw a0,0(s5)
    lw a1,4(s5)
    addi a4,a4,-1
    and a4,a1,a4
    add a4,a4,t0
    srli a3,a1,20
    srli a5,a0,24
    slli a4,a4,8
    andi a3,a3,2047
    or a4,a4,a5
    slli a6,a0,8
    srli t4,a1,31
    srai t3,a1,31
    addi a5,a3,-1075
    bne a3,zero,.Lencode_all_106
.Lencode_all_107:
    mv a2,t5
    sw t2,28(sp)
    sw t6,20(sp)
    call slow_quantize
    mv a5,a0
    sw a5,0(s6)
    addi a4,s6,2047
    mv a2,a1
    lw a5,16(sp)
    addi s5,s5,1024
    sw a2,1(a4)
    lw t2,28(sp)
    lw t6,20(sp)
    li t0,1048576
    addi s6,s6,4
    bne s5,a5,.Lencode_all_105
.Lencode_all_108:
    addi s4,s4,16
    bltu s4,t6,.Lencode_all_104
    lw a5,36(sp)
    beq a5,zero,.Lencode_all_91
.Lencode_all_100:
    fence rw, rw
    lw a5,76(sp)
    sw s2,0(a5)
    bltu s8,s11,.Lencode_all_98
    j .Lencode_all_80
.Lencode_all_90:
    lbu a5,147(sp)
    li a4,131072
    add s3,s3,a4
    li s9,0
    beq a5,zero,.Lencode_all_109
.Lencode_all_110:
    li a5,4096
    addi t6,a5,-640
    li s4,0
    j .Lencode_all_103
.Lencode_all_99:
    li a4,344064
    neg a5,s4
    and a5,a5,a4
    lbu a0,147(sp)
    lw a2,36(sp)
    li a1,393216
    add a1,a5,a1
    call fix97
    fence rw, rw
    lw a5,116(sp)
    sw s2,0(a5)
    lw a5,24(sp)
    bleu a5,s7,.Lencode_all_100
    lbu a5,147(sp)
    li a4,131072
    add s3,s3,a4
    bne a5,zero,.Lencode_all_102
.Lencode_all_111:
    lw a5,36(sp)
    li a4,808
    mul a5,a5,a4
    lw a4,104(sp)
    addi s6,a4,216
    lw a4,56(sp)
    slli s6,s6,4
    mulhu a5,a5,a4
    srli a5,a5,1
    addi a5,a5,216
    slli t6,a5,4
    bleu t6,s6,.Lencode_all_100
    li s9,0
.Lencode_all_112:
    li a5,24576
    addi a5,a5,1024
    li t0,1048576
    sw a5,20(sp)
.Lencode_all_113:
    srli a4,s6,8
    andi a4,a4,3
    srli a5,s6,13
    sh2add a5,a5,a4
    srli a4,s6,4
    andi a4,a4,15
    slli a5,a5,4
    add a5,a5,a4
    lw a3,20(sp)
    srli s4,s6,6
    slli a4,a5,7
    andi s4,s4,112
    add a5,a5,a3
    add s4,s4,a4
    srli s5,s6,9
    sh3add s4,s4,s3
    slli t2,a5,2
    addi a5,s4,128
    slli s5,s5,10
    sw a5,16(sp)
    andi a5,s6,511
    add s5,s5,a5
    sh2add s5,s5,s10
    j .Lencode_all_114
.Lencode_all_115:
    add a3,a3,t5
    li a4,8
    addi a2,a3,24
    sub t1,a4,a3
    sll a7,a5,a2
    srl a4,a6,t1
    or a4,a4,a7
    andi a7,a4,1
    sll a6,a6,a2
    li a2,-2147483648
    sub a2,a2,a7
    sgtu a2,a6,a2
    add a2,a4,a2
    sltu a4,a2,a4
    srl a5,a5,t1
    add a5,a5,a4
    addi a4,a3,23
    li a3,30
    xor a5,a5,t3
    bgtu a4,a3,.Lencode_all_116
    xor a4,a2,t3
    add a4,a4,t4
    sltu a2,a2,t4
    add a2,a5,a2
    sw a4,0(s5)
    addi a5,s5,2047
    sw a2,1(a5)
    lw a5,16(sp)
    addi s4,s4,8
    addi s5,s5,4
    beq s4,a5,.Lencode_all_117
.Lencode_all_114:
    lw t5,0(t2)
    li a5,1048576
    lw a0,0(s4)
    lw a1,4(s4)
    addi a5,a5,-1
    and a5,a1,a5
    add a5,a5,t0
    srli a4,a0,24
    slli a5,a5,8
    or a5,a5,a4
    srli a4,a1,20
    andi a4,a4,2047
    slli a6,a0,8
    srli t4,a1,31
    srai t3,a1,31
    addi a3,a4,-1075
    bne a4,zero,.Lencode_all_115
.Lencode_all_116:
    mv a2,t5
    sw t2,32(sp)
    sw t6,28(sp)
    call slow_quantize
    mv a4,a0
    addi a5,s5,2047
    sw a4,0(s5)
    mv a2,a1
    sw a2,1(a5)
    lw a5,16(sp)
    addi s4,s4,8
    lw t2,32(sp)
    lw t6,28(sp)
    li t0,1048576
    addi s5,s5,4
    bne s4,a5,.Lencode_all_114
.Lencode_all_117:
    addi s6,s6,16
    bltu s6,t6,.Lencode_all_113
    lw a5,36(sp)
    bne a5,zero,.Lencode_all_100
    j .Lencode_all_91
.Lencode_all_88:
    lw a6,156(sp)
    mv a5,s8
    add a6,s8,a6
    addi a4,sp,160
    addi a3,sp,176
    andi a6,a6,7
    addi a2,sp,148
    addi a1,sp,168
    addi a0,sp,147
    sw a7,16(sp)
    call encode_panel
    lw a5,304(s5)
    lw a3,496(s6)
    lw a7,16(sp)
    add a5,a5,a3
    sub a5,a5,s9
    sw a5,304(s5)
    lw a5,496(s6)
    lw a3,496(s6)
    sub a5,a5,a7
    sw a3,12(sp)
    lw a3,48(sp)
    li a4,1
    add a5,a3,a5
    sw a5,48(sp)
    bleu s7,a4,.Lencode_all_90
.Lencode_all_89:
    li a5,344064
    neg s4,s4
    and s4,s4,a5
    li a5,393216
    add s4,s4,a5
    lbu a0,147(sp)
    mv a1,s4
    li a2,0
    call fix97
    li a5,45056
.Lencode_all_118:
    lw a4,420(a5)
    bltu a4,s2,.Lencode_all_118
    fence rw, rw
    li a5,45056
.Lencode_all_119:
    lw a4,424(a5)
    bgtu s2,a4,.Lencode_all_119
    fence rw, rw
    li a5,45056
.Lencode_all_120:
    lw a4,428(a5)
    bltu a4,s2,.Lencode_all_120
    fence rw, rw
    lw a3,160(sp)
    lw a5,200(sp)
    lw a2,156(sp)
    lbu a1,0(a3)
    addi a4,s7,-2
    lw s9,516(a5)
    add a2,a4,a2
    andi a3,a2,7
    beq a1,zero,.Lencode_all_121
    lw a1,164(sp)
    sh2add a7,a3,sp
    lw t1,56(sp)
    lw a0,0(a1)
    lui a3,%hi(.LkANCHOR0)
    addi a3,a3,%lo(.LkANCHOR0)
    mulhu a1,a0,t1
    lw a6,0(a3)
    srli a1,a1,3
    sw a6,224(sp)
    sh1add a1,a1,a1
    lw a6,12(a3)
    slli a1,a1,2
    sub a1,a0,a1
    lw t3,4(a3)
    mulhu t1,a1,t1
    lw t4,8(a3)
    lw a1,20(a3)
    lw a0,16(a3)
    sw a6,236(sp)
    lw a6,24(a3)
    lw a3,28(a3)
    sw t3,228(sp)
    sw a3,252(sp)
    sw t4,232(sp)
    sw a0,240(sp)
    sw a1,244(sp)
    sw a6,248(sp)
    lw a1,224(a7)
    andi a3,t1,-4
    add a3,a3,a1
.Lencode_all_121:
    lw t3,88(sp)
    lw t5,56(sp)
    srli a1,a3,3
    mulhu a0,t3,t5
    addi a6,a1,12
    srli a7,a0,1
    andi a1,a3,3
    lw t1,168(sp)
    sh1add a1,a1,a1
    srli a3,a3,2
    andi a0,a0,-2
    add a1,a1,a6
    add a0,a0,a7
    andi a3,a3,1
    lw a7,172(sp)
    slli a1,a1,6
    addi a3,a3,17
    sub a0,t3,a0
    lbu a6,0(t1)
    or a3,a1,a3
    slli a0,a0,6
    add t4,a3,a0
    lw a3,0(a7)
    beq a6,zero,.Lencode_all_122
    mulhu a1,a3,t5
    andi a0,a2,1
    srli a2,a1,2
    sh1add a2,a2,a2
    slli a2,a2,1
    sub a2,a3,a2
    srli a1,a1,3
    sh1add a1,a1,a1
    sh1add a1,a1,a2
    sh1add a3,a1,a0
.Lencode_all_122:
    lbu a1,147(sp)
    li a2,12288
    addi a2,a2,-1014
    add a1,a1,a2
    slli a1,a1,2
    li a2,45056
    lw a1,0(a1)
    lw a2,200(a2)
    srli a6,a4,3
    mul a3,a2,a3
    li a7,0
    slli a3,a3,14
    add t3,a3,a1
    li a2,0
    li a3,0
    li t5,18
    li t1,16384
    li t6,1
    li t0,21
.Lencode_all_123:
    addi a0,a5,2047
    add a3,a3,a6
    sw s4,1(a0)
    add a3,a3,a7
    lw a7,204(sp)
    sw zero,5(a0)
    addi a1,a5,2047
    slli a0,a3,14
    sw a7,9(a1)
    add a0,a0,t3
    sw a0,13(a1)
    sw zero,17(a1)
    sw t4,21(a1)
    sw t5,29(a1)
    sw t1,33(a1)
    fence rw, rw
    addi a5,a5,2047
    addi a5,a5,65
    sw t6,0(a5)
.Lencode_all_124:
    lw a3,0(a5)
    bne a3,zero,.Lencode_all_124
    addi a2,a2,1
    beq a2,t0,.Lencode_all_125
    lw a3,148(sp)
    lw a1,136(sp)
    lw a5,200(sp)
    mul a3,a2,a3
    add s4,s4,t1
    srli a7,a1,3
    j .Lencode_all_123
.Lencode_all_86:
    addi a3,s2,-2
    li a5,45056
.Lencode_all_126:
    lw a2,272(a5)
    bltu a2,a3,.Lencode_all_126
    fence rw, rw
    j .Lencode_all_87
.Lencode_all_84:
    lw a5,176(sp)
    lw a4,196(sp)
    lw a3,256(a5)
    slli a2,a3,15
    bge a2,zero,.Lencode_all_127
    addi a1,a5,100
    li a2,16
.Lencode_all_128:
    lw a3,0(a1)
    andi a3,a3,255
    bne a3,a2,.Lencode_all_128
.Lencode_all_127:
    addi a5,a5,576
    sh2add a5,a4,a5
.Lencode_all_129:
    lw a4,0(a5)
    bne a4,zero,.Lencode_all_129
    fence rw, rw
    j .Lencode_all_85
.Lencode_all_125:
    lw a2,148(sp)
    srli a5,a4,6
    add a5,a5,a2
    slli a5,a5,4
    andi a4,a6,7
    add a5,a5,a4
    slli a5,a5,10
    addi a1,a6,1
    add a5,a5,t3
    li a3,1024
    bne a2,a1,.Lencode_all_130
    li a3,8
    sub a3,a3,a4
    slli a3,a3,10
.Lencode_all_130:
    li a4,1376256
    sub a6,a5,a4
    mv a7,a4
    li t1,18
    li t3,1
.Lencode_all_131:
    lw a5,200(sp)
    lw a0,204(sp)
    addi a2,a5,2047
    sw a4,1(a2)
    sw zero,5(a2)
    sw a0,9(a2)
    add a0,a6,a4
    sw a0,13(a2)
    sw zero,17(a2)
    sw t4,21(a2)
    sw t1,29(a2)
    sw a3,33(a2)
    fence rw, rw
    addi a5,a5,2047
    addi a5,a5,65
    sw t3,0(a5)
.Lencode_all_132:
    lw a2,0(a5)
    bne a2,zero,.Lencode_all_132
    beq a4,a7,.Lencode_all_133
    lw a5,24(sp)
    bleu a5,s7,.Lencode_all_91
    lbu a5,147(sp)
    li a4,131072
    add s3,s3,a4
    bne a5,zero,.Lencode_all_110
.Lencode_all_109:
    li a5,4096
    addi t6,a5,-640
    li s6,0
    j .Lencode_all_112
.Lencode_all_95:
    lw a5,200(sp)
    li a2,22
    addi a5,a5,516
.Lencode_all_134:
    lw a4,0(a5)
    sub a4,a4,s9
    bleu a4,a2,.Lencode_all_134
    fence rw, rw
    j .Lencode_all_96
.Lencode_all_7:
    addi s5,sp,160
    addi s4,sp,176
    addi s3,sp,148
    addi s2,sp,168
    mv a4,s5
    mv a3,s4
    mv a2,s3
    mv a1,s2
    li a6,0
    addi a0,sp,147
    call encode_panel
    lw a5,24(sp)
    bne a5,zero,.Lencode_all_9
    lw a5,44(sp)
    sw a5,12(sp)
    j .Lencode_all_74
.Lencode_all_133:
    li a4,1384448
    j .Lencode_all_131
.Lencode_all_101:
    li a5,131072
    add s3,s3,a5
    j .Lencode_all_111
.Lencode_all_10:
    li a5,1
    sw zero,32(sp)
    j .Lencode_all_52
.Lencode_all_57:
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
.Lencode_all_135:
    li a5,-5169152
    lw a5,496(a5)
    lw a4,108(sp)
    li s0,45056
    sub a5,a5,a4
    sw a5,236(s0)
    lw a5,48(sp)
    sw a5,240(s0)
    lw a5,60(sp)
    sw a5,244(s0)
    lw a5,64(sp)
    sw a5,248(s0)
    lw a5,68(sp)
    sw a5,252(s0)
    lw a0,384(s0)
    ori a0,a0,1
    call any_worker
    andi a5,a0,1
    addi a5,a5,20
    sw a5,12(s0)
    lw a5,12(s0)
    sw a5,388(s0)
    fence rw, rw
    li a5,1
    lw ra,316(sp)
    sw a5,276(s0)
    lw s0,312(sp)
    addi sp,sp,320
    jr ra
.Lencode_all_3:
    sw zero,64(sp)
    sw zero,60(sp)
    sw zero,48(sp)
    sw zero,68(sp)
    j .Lencode_all_135
.Lencode_all_60:
    mv a3,a1
    j .Lencode_all_66
    .size encode_all, .-encode_all
