    .section .encoder,"ax",@progbits
    .align 2
    .type rescale, @function
rescale:
    addi sp,sp,-80
    sw ra,76(sp)
    sw a1,0(sp)
    bgeu a3,a4,.Lrescale_0
    sw a5,8(sp)
    li a5,28672
    addi a5,a5,-2048
    add a4,a4,a5
    sw s6,48(sp)
    addi a0,a0,4
    mv s6,a2
    slli a2,a3,10
    add a3,a3,a5
    slli a5,a4,2
    sw s0,72(sp)
    sw s1,68(sp)
    sw s2,64(sp)
    sw s3,60(sp)
    sw s5,52(sp)
    sw s7,44(sp)
    sw s8,40(sp)
    sw s4,56(sp)
    sw s9,36(sp)
    sw s10,32(sp)
    sw s11,28(sp)
    sw a6,12(sp)
    add s3,a0,a2
    slli s2,a3,2
    sw a5,4(sp)
    neg s5,s6
    addi s7,a1,512
    li s8,2045
    li s1,45056
    li s0,1
.Lrescale_1:
    lw s9,0(sp)
    mv s11,s3
    sub a5,s7,s9
    addi a5,a5,-4
    srli a5,a5,2
    addi a5,a5,1
    andi a5,a5,3
    li s10,-4096
    beq a5,zero,.Lrescale_2
    li a2,1
    beq a5,a2,.Lrescale_3
    li a2,2
    beq a5,a2,.Lrescale_4
    lw a5,0(sp)
    lw a2,0(a5)
    lw a1,0(s3)
    xor a2,a2,s5
    srli a0,a1,20
    andi a0,a0,2047
    add a2,a2,s6
    beq a0,zero,.Lrescale_5
    add t1,a2,a0
    addi t1,t1,-1
    bgtu t1,s8,.Lrescale_6
    slli a2,a2,20
    add a2,a2,a1
    sw a2,0(s3)
.Lrescale_7:
    lw a5,0(sp)
    max s10,s10,a0
    addi s11,s3,8
    addi s9,a5,4
.Lrescale_4:
    lw a2,0(s9)
    lw a1,0(s11)
    xor a2,a2,s5
    srli a0,a1,20
    andi a0,a0,2047
    add a2,a2,s6
    beq a0,zero,.Lrescale_8
    add t1,a2,a0
    addi t1,t1,-1
    bgtu t1,s8,.Lrescale_9
    slli a2,a2,20
    add a2,a2,a1
    sw a2,0(s11)
.Lrescale_10:
    addi s9,s9,4
    max s10,s10,a0
    addi s11,s11,8
.Lrescale_3:
    lw a2,0(s9)
    lw a1,0(s11)
    xor a2,a2,s5
    srli a0,a1,20
    andi a0,a0,2047
    add a2,a2,s6
    beq a0,zero,.Lrescale_11
    add t1,a2,a0
    addi t1,t1,-1
    bgtu t1,s8,.Lrescale_12
    slli a2,a2,20
    add a2,a2,a1
    sw a2,0(s11)
.Lrescale_13:
    addi s9,s9,4
    max s10,s10,a0
    addi s11,s11,8
    bne s7,s9,.Lrescale_2
    j .Lrescale_14
.Lrescale_15:
    add t1,a2,a0
    addi t1,t1,-1
    bgtu t1,s8,.Lrescale_16
    slli a2,a2,20
    add a2,a2,a1
    sw a2,0(s11)
.Lrescale_17:
    lw a2,4(s9)
    max s10,s10,a0
    lw a1,8(s11)
    xor a2,a2,s5
    srli a0,a1,20
    andi a0,a0,2047
    add a2,a2,s6
    addi s9,s9,4
    addi s4,s11,8
    beq a0,zero,.Lrescale_18
    add t1,a2,a0
    addi t1,t1,-1
    bgtu t1,s8,.Lrescale_19
    slli a2,a2,20
    add a2,a2,a1
    sw a2,8(s11)
.Lrescale_20:
    lw a2,4(s9)
    max s10,s10,a0
    lw a1,8(s4)
    xor a2,a2,s5
    srli a0,a1,20
    andi a0,a0,2047
    add a2,a2,s6
    beq a0,zero,.Lrescale_21
    add t1,a2,a0
    addi t1,t1,-1
    bgtu t1,s8,.Lrescale_22
    slli a2,a2,20
    add a2,a2,a1
    sw a2,8(s4)
.Lrescale_23:
    lw a2,8(s9)
    max s10,s10,a0
    lw a1,16(s4)
    xor a2,a2,s5
    srli a0,a1,20
    andi a0,a0,2047
    add a2,a2,s6
    beq a0,zero,.Lrescale_24
    add t1,a2,a0
    addi t1,t1,-1
    bgtu t1,s8,.Lrescale_25
    slli a2,a2,20
    add a2,a2,a1
    sw a2,16(s4)
.Lrescale_26:
    addi s9,s9,12
    max s10,s10,a0
    addi s11,s4,24
    beq s7,s9,.Lrescale_14
.Lrescale_2:
    lw a2,0(s9)
    lw a1,0(s11)
    xor a2,a2,s5
    srli a0,a1,20
    andi a0,a0,2047
    add a2,a2,s6
    bne a0,zero,.Lrescale_15
    addi a0,s11,-4
    call rescale_edge
    j .Lrescale_17
.Lrescale_24:
    addi a0,s4,12
    addi s9,s9,12
    call rescale_edge
    max s10,s10,a0
    addi s11,s4,24
    bne s7,s9,.Lrescale_2
.Lrescale_14:
    lw a5,8(sp)
    beq a5,zero,.Lrescale_27
    li a5,-4096
    beq s10,a5,.Lrescale_28
    lw a5,12(sp)
    li a2,1083
    sub a2,a2,s10
    bne a5,zero,.Lrescale_29
    li a1,4096
    lw a5,0(s2)
    addi a0,a1,1083
    beq s10,a0,.Lrescale_30
    add a1,a5,a1
    snez a1,a1
    sgt a0,a2,a5
    and a1,a1,a0
    beq a1,zero,.Lrescale_29
.Lrescale_30:
    sw a5,0(s2)
.Lrescale_27:
    lw a5,4(sp)
    addi s2,s2,4
    addi s3,s3,1024
    bne s2,a5,.Lrescale_1
    lw s0,72(sp)
    lw s1,68(sp)
    lw s2,64(sp)
    lw s3,60(sp)
    lw s4,56(sp)
    lw s5,52(sp)
    lw s6,48(sp)
    lw s7,44(sp)
    lw s8,40(sp)
    lw s9,36(sp)
    lw s10,32(sp)
    lw s11,28(sp)
.Lrescale_0:
    lw ra,76(sp)
    addi sp,sp,80
    jr ra
.Lrescale_21:
    addi a0,s4,4
    call rescale_edge
    j .Lrescale_23
.Lrescale_18:
    addi a0,s11,4
    call rescale_edge
    j .Lrescale_20
.Lrescale_19:
    sw s0,440(s1)
    j .Lrescale_20
.Lrescale_16:
    sw s0,440(s1)
    j .Lrescale_17
.Lrescale_25:
    sw s0,440(s1)
    j .Lrescale_26
.Lrescale_22:
    sw s0,440(s1)
    j .Lrescale_23
.Lrescale_29:
    mv a5,a2
    j .Lrescale_30
.Lrescale_28:
    lw a4,12(sp)
    bne a4,zero,.Lrescale_30
    lw a5,0(s2)
    j .Lrescale_30
.Lrescale_12:
    sw s0,440(s1)
    j .Lrescale_13
.Lrescale_11:
    addi a0,s11,-4
    call rescale_edge
    j .Lrescale_13
.Lrescale_8:
    addi a0,s11,-4
    call rescale_edge
    j .Lrescale_10
.Lrescale_9:
    sw s0,440(s1)
    j .Lrescale_10
.Lrescale_5:
    addi a0,s3,-4
    call rescale_edge
    j .Lrescale_7
.Lrescale_6:
    sw s0,440(s1)
    j .Lrescale_7
    .size rescale, .-rescale
    .align 2
    .type scan_rows, @function
scan_rows:
    addi sp,sp,-80
    sw a3,20(sp)
    sw a4,28(sp)
    bgeu a1,a2,.Lrescale_31
    slli a4,a1,10
    sh2add a3,a2,a5
    sw s0,76(sp)
    sw s4,60(sp)
    sw s5,56(sp)
    sw s7,48(sp)
    addi s4,a0,1028
    addi s7,a0,4
    addi s5,a0,1024
    li s0,-2147483648
    sw s2,68(sp)
    sw s9,40(sp)
    sh3add s9,a1,a5
    sw s10,36(sp)
    sw s1,72(sp)
    sw s3,64(sp)
    sw s8,44(sp)
    sw s11,32(sp)
    sw a3,24(sp)
    add s4,s4,a4
    add s10,a0,a4
    add s7,s7,a4
    add s5,s5,a4
    addi s0,s0,-1
    addi s9,s9,1024
    li s2,10
    sw s6,52(sp)
    sh2add s6,a1,a5
.Lrescale_32:
    sub a5,s4,s7
    addi a5,a5,-8
    srli a5,a5,3
    addi a5,a5,1
    andi a5,a5,7
    mv a3,s7
    li a1,0
    beq a5,zero,.Lrescale_33
    li a4,1
    beq a5,a4,.Lrescale_34
    li a4,2
    beq a5,a4,.Lrescale_35
    li a4,3
    beq a5,a4,.Lrescale_36
    li a4,4
    beq a5,a4,.Lrescale_37
    li a4,5
    beq a5,a4,.Lrescale_38
    li a4,6
    beq a5,a4,.Lrescale_39
    lw a4,0(s7)
    addi a3,s7,8
    and a5,a4,s0
    maxu a1,a5,zero
.Lrescale_39:
    lw a4,0(a3)
    addi a3,a3,8
    and a5,a4,s0
    maxu a1,a1,a5
.Lrescale_38:
    lw a4,0(a3)
    addi a3,a3,8
    and a5,a4,s0
    maxu a1,a1,a5
.Lrescale_37:
    lw a4,0(a3)
    addi a3,a3,8
    and a5,a4,s0
    maxu a1,a1,a5
.Lrescale_36:
    lw a4,0(a3)
    addi a3,a3,8
    and a5,a4,s0
    maxu a1,a1,a5
.Lrescale_35:
    lw a4,0(a3)
    addi a3,a3,8
    and a5,a4,s0
    maxu a1,a1,a5
.Lrescale_34:
    lw a4,0(a3)
    addi a3,a3,8
    and a5,a4,s0
    mv a2,a1
    maxu a1,a1,a5
    beq a3,s4,.Lrescale_40
.Lrescale_33:
    lw a4,0(a3)
    addi a2,a3,8
    and a5,a4,s0
    lw a4,8(a3)
    maxu a1,a1,a5
    and a5,a4,s0
    lw a4,16(a3)
    maxu a1,a1,a5
    addi a3,a2,56
    and a5,a4,s0
    lw a4,16(a2)
    maxu a1,a1,a5
    and a5,a4,s0
    lw a4,24(a2)
    maxu a1,a1,a5
    and a5,a4,s0
    lw a4,32(a2)
    maxu a1,a1,a5
    and a5,a4,s0
    lw a4,40(a2)
    maxu a1,a1,a5
    and a5,a4,s0
    lw a4,48(a2)
    maxu a1,a1,a5
    mv a2,a1
    and a5,a4,s0
    maxu a1,a1,a5
    bne a3,s4,.Lrescale_33
.Lrescale_40:
    srli s1,a1,20
    addi s11,s6,512
    beq s1,zero,.Lrescale_41
    lw a5,20(sp)
    mv s8,s1
    bne a5,zero,.Lrescale_42
    lw a5,512(s6)
    or a1,a1,a5
.Lrescale_42:
    ble s1,s2,.Lrescale_43
    sub a5,s4,s7
    addi a5,a5,-8
    srli a5,a5,3
    addi a5,a5,1
    andi a5,a5,3
    mv a7,s7
    li a0,0
    li a6,0
    beq a5,zero,.Lrescale_44
    li a4,1
    beq a5,a4,.Lrescale_45
    li a4,2
    beq a5,a4,.Lrescale_46
    lw a2,0(s7)
    addi a7,s7,8
    slli a3,a2,1
    srli t0,a2,11
    srli t6,a3,21
    andi t5,t0,511
    sub a5,s1,t6
    addi t1,t5,512
    minu a5,a5,s2
    srl a4,t1,a5
    addi a3,a4,1
    mul a6,a3,a3
    mv a0,a4
.Lrescale_46:
    lw a2,0(a7)
    addi a7,a7,8
    slli a3,a2,1
    srli t0,a2,11
    srli t6,a3,21
    andi t5,t0,511
    sub a5,s1,t6
    addi t1,t5,512
    minu a5,a5,s2
    srl a4,t1,a5
    addi a3,a4,1
    mul t2,a3,a3
    add a0,a0,a4
    add a6,a6,t2
.Lrescale_45:
    lw a2,0(a7)
    addi a7,a7,8
    slli a3,a2,1
    srli t0,a2,11
    srli t6,a3,21
    andi t5,t0,511
    sub a5,s1,t6
    addi t1,t5,512
    minu a5,a5,s2
    srl a4,t1,a5
    addi a3,a4,1
    mul t2,a3,a3
    add a0,a0,a4
    add a6,a6,t2
    beq a7,s4,.Lrescale_47
.Lrescale_44:
    lw a2,0(a7)
    addi s3,a7,8
    slli a3,a2,1
    srli t0,a2,11
    lw a2,8(a7)
    srli t6,a3,21
    andi t5,t0,511
    slli a3,a2,1
    srli t0,a2,11
    sub a5,s1,t6
    lw a2,16(a7)
    minu a5,a5,s2
    addi t1,t5,512
    srli t6,a3,21
    srl a4,t1,a5
    andi t5,t0,511
    slli a3,a2,1
    srli t0,a2,11
    sub a5,s1,t6
    lw a2,16(s3)
    minu a5,a5,s2
    addi t1,t5,512
    srli t6,a3,21
    addi a3,a4,1
    andi t5,t0,511
    mul t2,a3,a3
    add a0,a0,a4
    slli a3,a2,1
    srl a4,t1,a5
    srli t0,a2,11
    sub a5,s1,t6
    addi t1,t5,512
    minu a5,a5,s2
    srli t6,a3,21
    andi t5,t0,511
    addi a3,a4,1
    add a0,a0,a4
    srl a4,t1,a5
    sub a5,s1,t6
    addi t1,t5,512
    minu a5,a5,s2
    add a6,a6,t2
    mul t2,a3,a3
    add a0,a0,a4
    addi a3,a4,1
    srl a4,t1,a5
    add a6,a6,t2
    mul t2,a3,a3
    addi a3,a4,1
    add a6,a6,t2
    mul t2,a3,a3
    addi a7,s3,24
    add a0,a0,a4
    add a6,a6,t2
    bne a7,s4,.Lrescale_44
.Lrescale_47:
    lw a5,20(sp)
    addi a3,s6,2047
    sw a6,8(sp)
    sw zero,12(sp)
    addi a3,a3,1
    bne a5,zero,.Lrescale_48
    lw a2,0(s6)
    ble a2,s8,.Lrescale_49
    lw t3,0(s9)
    sub t0,a2,s8
    lw t4,4(s9)
    slli a6,t0,1
    li a5,63
    bgt a6,a5,.Lrescale_50
    addi a7,a6,-32
    blt a7,zero,.Lrescale_51
    lw a4,8(sp)
    lw a5,12(sp)
    li t1,-1
    sll t1,t1,a7
    li t5,0
    andn t1,a5,t1
    andn t5,a4,t5
    or t1,t5,t1
    snez t5,t1
    blt a7,zero,.Lrescale_52
.Lrescale_53:
    srl a7,a5,a7
    li a6,0
.Lrescale_54:
    add a4,a7,t3
    add a5,a6,t4
    sltu a7,a4,a7
    add a6,a4,t5
    lw t1,0(a3)
    add a7,a7,a5
    sltu a4,a6,a4
    srl t0,a0,t0
    add a5,a4,a7
    sw a6,8(sp)
    sw a5,12(sp)
    add a0,t0,t1
.Lrescale_55:
    mv s8,a2
.Lrescale_48:
    lw a6,8(sp)
    lw a7,12(sp)
    sw a6,0(s9)
    sw a7,4(s9)
    lw a5,28(sp)
    sw a0,0(a3)
    beq a5,zero,.Lrescale_56
    clz a5,a6
    addi a5,a5,32
    beq a7,zero,.Lrescale_57
    clz a5,a7
.Lrescale_57:
    srai a5,a5,1
    addi a4,a5,-12
    slli a4,a4,1
    addi a3,a4,-32
    blt a3,zero,.Lrescale_58
    lw a4,8(sp)
    sll a3,a4,a3
    li a4,0
.Lrescale_59:
    li a2,120
    bgtu a3,a2,.Lrescale_60
    bne a3,a2,.Lrescale_61
    bne a4,zero,.Lrescale_60
.Lrescale_61:
    li a4,45056
    addi a5,a5,29
    lw a4,8(a4)
    sub a5,a5,s8
    addi s8,a5,1032
    beq a1,zero,.Lrescale_62
.Lrescale_63:
    lw t1,8(sp)
    mul a3,a0,a0
    sh3add a4,a4,a4
    lw t2,12(sp)
    mulhu a0,a0,a0
    slli a5,a4,10
    mulhu a1,a5,t1
    srli a6,a3,28
    mul a2,t2,a5
    slli a4,a0,4
    add a2,a2,a1
    mul a5,a5,t1
    add a4,a6,a4
    slli a3,a3,4
    li a1,1
    bgtu a2,a4,.Lrescale_56
    beq a2,a4,.Lrescale_64
.Lrescale_65:
    li a1,0
.Lrescale_56:
    sw a1,0(s11)
    lw a5,24(sp)
    sw s8,0(s6)
    addi s6,s6,4
    addi s9,s9,8
    addi s4,s4,1024
    addi s10,s10,1024
    addi s7,s7,1024
    addi s5,s5,1024
    bne s6,a5,.Lrescale_32
    lw s0,76(sp)
    lw s1,72(sp)
    lw s2,68(sp)
    lw s3,64(sp)
    lw s4,60(sp)
    lw s5,56(sp)
    lw s6,52(sp)
    lw s7,48(sp)
    lw s8,44(sp)
    lw s9,40(sp)
    lw s10,36(sp)
    lw s11,32(sp)
.Lrescale_31:
    addi sp,sp,80
    jr ra
.Lrescale_60:
    li a4,45056
    addi a5,a5,28
    lw a4,8(a4)
    sub a5,a5,s8
    addi s8,a5,1032
    bne a1,zero,.Lrescale_63
.Lrescale_62:
    li a1,2
    j .Lrescale_56
.Lrescale_41:
    lw a4,20(sp)
    beq a4,zero,.Lrescale_66
    or a4,a2,a5
    beq a4,zero,.Lrescale_67
.Lrescale_68:
    li t5,12
    li s8,1
.Lrescale_69:
    li t6,1048576
    addi t1,t6,-1
    mv a3,s7
    li a0,0
    li a6,0
    addi a7,s8,10
.Lrescale_70:
    lw a5,0(a3)
    mv a2,a7
    srli a4,a5,20
    andi a4,a4,2047
    and a5,a5,t1
    beq a4,zero,.Lrescale_71
    sub a2,t5,a4
    or a5,a5,t6
.Lrescale_71:
    srl a5,a5,a2
    addi a4,a5,1
    mul a4,a4,a4
    addi a3,a3,8
    add a0,a0,a5
    add a6,a6,a4
    bne s4,a3,.Lrescale_70
    j .Lrescale_47
.Lrescale_66:
    lw a4,0(s11)
    or a4,a1,a4
    bne a4,zero,.Lrescale_72
.Lrescale_67:
    mv a5,s10
.Lrescale_73:
    lw a3,0(a5)
    addi a5,a5,8
    or a4,a4,a3
    bne s5,a5,.Lrescale_73
    li s8,1
.Lrescale_74:
    mv a1,a4
    addi t5,s8,11
    j .Lrescale_69
.Lrescale_72:
    mv a1,a4
    j .Lrescale_68
.Lrescale_49:
    lw a4,0(s9)
    sub a2,s8,a2
    lw a5,4(s9)
    slli a6,a2,1
    li a7,63
    bgt a6,a7,.Lrescale_75
    addi t5,a6,-32
    srl a7,a5,t5
    li t1,0
    bge t5,zero,.Lrescale_76
    li t1,31
    slli a7,a5,1
    sub t1,t1,a6
    sll t1,a7,t1
    srl a7,a4,a6
    add a7,t1,a7
    srl t1,a5,a6
.Lrescale_76:
    lw t3,8(sp)
    lw t4,12(sp)
    add t3,a7,t3
    add t1,t1,t4
    sltu a7,t3,a7
    add t6,a7,t1
    blt t5,zero,.Lrescale_77
    li t1,-1
    sll t1,t1,t5
    li a7,0
.Lrescale_78:
    andn a7,a4,a7
    andn t1,a5,t1
    or a5,a7,t1
    snez a5,a5
    add a6,a5,t3
    lw a4,0(a3)
    sltu a5,a6,a5
    srl a4,a4,a2
    add a5,a5,t6
    sw a6,8(sp)
    sw a5,12(sp)
    add a0,a0,a4
    j .Lrescale_48
.Lrescale_58:
    lw a6,8(sp)
    lw a7,12(sp)
    li a3,31
    sub a3,a3,a4
    srli a2,a6,1
    srl a2,a2,a3
    sll a3,a7,a4
    add a3,a2,a3
    sll a4,a6,a4
    j .Lrescale_59
.Lrescale_75:
    lw a6,8(sp)
    or a5,a4,a5
    snez a5,a5
    add a5,a6,a5
    sltu a4,a5,a6
    sw a5,8(sp)
    sw a4,12(sp)
    j .Lrescale_48
.Lrescale_50:
    lw a5,8(sp)
    snez a0,a5
    add a0,t3,a0
    sltu a4,a0,t3
    add a5,a4,t4
    sw a0,8(sp)
    sw a5,12(sp)
    lw a0,0(a3)
    j .Lrescale_55
.Lrescale_51:
    li t1,31
    li t6,-2147483648
    sub t1,t1,a6
    li t5,-1
    addi t6,t6,-1
    srl t6,t6,t1
    lw a4,8(sp)
    sll t1,t5,a6
    lw a5,12(sp)
    add t1,t6,t1
    sll t5,t5,a6
    andn t1,a5,t1
    andn t5,a4,t5
    or t1,t5,t1
    snez t5,t1
    bge a7,zero,.Lrescale_53
.Lrescale_52:
    lw a5,12(sp)
    lw a4,8(sp)
    li a7,31
    sub a7,a7,a6
    slli t1,a5,1
    sll t1,t1,a7
    srl a7,a4,a6
    add a7,t1,a7
    srl a6,a5,a6
    j .Lrescale_54
.Lrescale_77:
    li a7,31
    li t4,-2147483648
    sub a7,a7,a6
    addi t4,t4,-1
    srl t4,t4,a7
    li a7,-1
    sll t1,a7,a6
    add t1,t4,t1
    sll a7,a7,a6
    j .Lrescale_78
.Lrescale_64:
    bgtu a5,a3,.Lrescale_56
    j .Lrescale_65
.Lrescale_43:
    mv a4,a1
    j .Lrescale_74
    .size scan_rows, .-scan_rows
