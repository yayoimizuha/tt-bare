    .section .encoder,"ax",@progbits
    .align 2
    .type prepare_wide_1, @function
prepare_wide_1:
    addi sp,sp,-64
    sw a1,12(sp)
    sw s5,40(sp)
    sw a0,8(sp)
    li a1,0
    beq a3,zero,.Lprepare_wide_1_0
    li a5,45056
    lw a1,440(a5)
    snez a1,a1
.Lprepare_wide_1_0:
    li a4,808
    li a5,-1431654400
    mul s5,a2,a4
    addi a5,a5,-1365
    mulhu s5,s5,a5
    srli s5,s5,1
    addi s5,s5,216
    slli s5,s5,4
    beq a2,zero,.Lprepare_wide_1_1
    addi a2,a2,-1
    mul a2,a2,a4
    mulhu a2,a2,a5
    srli a2,a2,1
    addi a2,a2,216
    slli a2,a2,4
    bgeu a2,s5,.Lprepare_wide_1_2
.Lprepare_wide_1_1:
    sw s7,32(sp)
    li t6,1073741824
    li s7,1048576
    sw s0,60(sp)
    sw s1,56(sp)
    sw s8,28(sp)
    sw s9,24(sp)
    sw s10,20(sp)
    sw s2,52(sp)
    sw s3,48(sp)
    sw s4,44(sp)
    sw s6,36(sp)
    sw s11,16(sp)
    addi s1,s7,-1
    addi t6,t6,-1
    li s9,63
    li s8,64
    li s10,31
    li s0,4096
.Lprepare_wide_1_3:
    srli a5,a2,9
    srli a0,a2,8
    sh1add s4,a5,a5
    andi a0,a0,3
    srli a5,a2,13
    sh2add a0,a5,a0
    srli t0,a2,6
    srli a5,a2,4
    andi a5,a5,15
    andi t0,t0,112
    add t0,t0,a5
    slli s4,s4,9
    andi a5,a2,511
    add s4,s4,a5
    lw a5,12(sp)
    slli t1,a0,11
    sh2add s4,s4,a5
    lw a5,8(sp)
    add t1,t1,t0
    sh3add t1,t1,a5
    slli s11,a0,6
    li a5,16384
    andi s6,t0,1
    sub t2,s11,s4
    add s2,t1,a5
    li a5,102400
    srli t0,t0,1
    add t2,t2,a5
    sh2add t0,t0,a3
    mv a7,s4
    slli s6,s6,4
.Lprepare_wide_1_4:
    add a5,t2,a7
    lw a0,0(a5)
    beq a3,zero,.Lprepare_wide_1_5
    lw a5,0(t0)
    srl a5,a5,s6
    sext.h a5,a5
    sub a0,a0,a5
.Lprepare_wide_1_5:
    lw t4,0(t1)
    lw t3,4(t1)
    srli a5,t3,20
    andi a5,a5,2047
    and t5,t3,s1
    bne a1,zero,.Lprepare_wide_1_6
    beq a5,zero,.Lprepare_wide_1_7
    add a0,a0,a5
    addi a0,a0,-1049
    or a5,t5,s7
    blt a0,zero,.Lprepare_wide_1_8
.Lprepare_wide_1_9:
    bgt a0,s9,.Lprepare_wide_1_10
    addi a4,a0,-32
    blt a4,zero,.Lprepare_wide_1_11
    sll a4,t4,a4
    li a6,0
.Lprepare_wide_1_12:
    beq a0,zero,.Lprepare_wide_1_13
    sub a0,s8,a0
    addi t5,a0,-32
    blt t5,zero,.Lprepare_wide_1_14
    srl a5,a5,t5
.Lprepare_wide_1_15:
    bge t3,zero,.Lprepare_wide_1_16
    or a0,a6,a4
    snez a0,a0
    add a5,a0,a5
    neg a4,a4
    snez a0,a6
    neg a5,a5
    sub a4,a4,a0
    neg a6,a6
.Lprepare_wide_1_16:
    srli a0,a6,30
    and a6,a6,t6
    sh2add a0,a4,a0
    sw a6,0(a7)
    addi t3,a7,2047
    srli a4,a4,28
    slli a5,a5,4
    and a0,a0,t6
    or a5,a5,a4
    sw a0,1(t3)
    add a4,a7,s0
    addi t1,t1,1024
    sw a5,0(a4)
    addi a7,a7,4
    bne t1,s2,.Lprepare_wide_1_4
    addi a2,a2,16
    bltu a2,s5,.Lprepare_wide_1_3
    lw s0,60(sp)
    lw s1,56(sp)
    lw s2,52(sp)
    lw s3,48(sp)
    lw s4,44(sp)
    lw s6,36(sp)
    lw s7,32(sp)
    lw s8,28(sp)
    lw s9,24(sp)
    lw s10,20(sp)
    lw s11,16(sp)
.Lprepare_wide_1_2:
    lw s5,40(sp)
    addi sp,sp,64
    jr ra
.Lprepare_wide_1_6:
    mv a6,t4
    mv a4,t5
    beq a5,zero,.Lprepare_wide_1_15
    or a4,t5,s7
    li a5,0
    j .Lprepare_wide_1_15
.Lprepare_wide_1_10:
    addi a5,a0,-64
    addi a0,a0,-96
    sll a5,t4,a5
    srai a0,a0,31
    and a5,a5,a0
    li a6,0
    li a4,0
    j .Lprepare_wide_1_15
.Lprepare_wide_1_7:
    or s3,t4,t5
    mv a6,t4
    mv a4,t5
    beq s3,zero,.Lprepare_wide_1_15
    addi a0,a0,-1048
    mv a5,t5
    bge a0,zero,.Lprepare_wide_1_9
.Lprepare_wide_1_8:
    ctz a4,a5
    addi a4,a4,32
    bne t4,zero,.Lprepare_wide_1_17
    neg a0,a0
    blt a4,a0,.Lprepare_wide_1_18
.Lprepare_wide_1_19:
    addi a6,a0,-32
    blt a6,zero,.Lprepare_wide_1_20
    srl a6,a5,a6
    li a4,0
.Lprepare_wide_1_13:
    li a5,0
    j .Lprepare_wide_1_15
.Lprepare_wide_1_14:
    slli t5,a5,1
    sub s3,s10,a0
    srl a5,t4,a0
    sll t5,t5,s3
    add a5,t5,a5
    j .Lprepare_wide_1_15
.Lprepare_wide_1_11:
    li a6,31
    srli a4,t4,1
    sub a6,a6,a0
    srl a6,a4,a6
    sll a4,a5,a0
    add a4,a6,a4
    sll a6,t4,a0
    j .Lprepare_wide_1_12
.Lprepare_wide_1_18:
    li a5,102400
    addi a5,a5,512
    add a5,s11,a5
    sub a5,a5,s4
    add a5,a5,a7
    li a4,1
    sw a4,0(a5)
    li a6,0
    li a4,0
    li a5,0
    j .Lprepare_wide_1_15
.Lprepare_wide_1_17:
    neg a0,a0
    ctz a4,t4
    blt a4,a0,.Lprepare_wide_1_18
    j .Lprepare_wide_1_19
.Lprepare_wide_1_20:
    li a4,31
    sub t5,a4,a0
    slli a4,a5,1
    srl a6,t4,a0
    sll t4,a4,t5
    add a6,t4,a6
    srl a4,a5,a0
    li a5,0
    j .Lprepare_wide_1_15
    .size prepare_wide_1, .-prepare_wide_1
    .align 2
    .type prepare_wide_0, @function
prepare_wide_0:
    addi sp,sp,-48
    sw s10,4(sp)
    sw s11,0(sp)
    sw s0,44(sp)
    mv s10,a0
    mv s11,a1
    li t0,0
    beq a3,zero,.Lprepare_wide_1_21
    li a5,45056
    lw t0,440(a5)
    snez t0,t0
.Lprepare_wide_1_21:
    li a4,808
    li a5,-1431654400
    mul s0,a2,a4
    addi a5,a5,-1365
    mulhu s0,s0,a5
    srli s0,s0,1
    addi s0,s0,216
    slli s0,s0,4
    beq a2,zero,.Lprepare_wide_1_22
    addi a2,a2,-1
    mul a2,a2,a4
    mulhu a2,a2,a5
    srli a2,a2,1
    addi a2,a2,216
    slli a2,a2,4
    bgeu a2,s0,.Lprepare_wide_1_23
.Lprepare_wide_1_22:
    sw s1,40(sp)
    sw s4,28(sp)
    li s1,1048576
    li s4,24576
    li t5,1073741824
    sw s2,36(sp)
    sw s3,32(sp)
    sw s5,24(sp)
    sw s6,20(sp)
    sw s7,16(sp)
    sw s8,12(sp)
    sw s9,8(sp)
    addi s4,s4,1024
    addi a1,s1,-1
    addi t5,t5,-1
    li s3,63
    li s2,64
    li s5,31
    li t2,4096
.Lprepare_wide_1_24:
    srli a5,a2,8
    andi a5,a5,3
    srli t6,a2,13
    sh2add t6,t6,a5
    srli a5,a2,4
    andi a5,a5,15
    slli t6,t6,4
    add t6,t6,a5
    srli t4,a2,6
    slli t3,t6,7
    srli a5,a2,9
    andi t4,t4,112
    sh1add t1,a5,a5
    add t6,t6,s4
    add t3,t3,t4
    slli t1,t1,9
    sh3add t3,t3,s10
    andi a5,a2,511
    add t1,t1,a5
    slli t6,t6,2
    sh2add t1,t1,s11
    addi a0,t3,128
.Lprepare_wide_1_25:
    lw a7,0(t6)
    beq a3,zero,.Lprepare_wide_1_26
    srli a5,t4,1
    andi a4,t4,1
    sh2add a5,a5,a3
    lw a5,0(a5)
    slli a4,a4,4
    srl a5,a5,a4
    sext.h a5,a5
    add a7,a7,a5
.Lprepare_wide_1_26:
    lw s7,0(t3)
    lw s6,4(t3)
    srli a5,s6,20
    andi a5,a5,2047
    and s8,s6,a1
    bne t0,zero,.Lprepare_wide_1_27
    beq a5,zero,.Lprepare_wide_1_28
    add a7,a7,a5
    addi a7,a7,-1049
    or s8,s8,s1
    blt a7,zero,.Lprepare_wide_1_29
.Lprepare_wide_1_30:
    bgt a7,s3,.Lprepare_wide_1_31
    addi a4,a7,-32
    blt a4,zero,.Lprepare_wide_1_32
    sll a4,s7,a4
    li a6,0
.Lprepare_wide_1_33:
    beq a7,zero,.Lprepare_wide_1_34
    sub a7,s2,a7
    addi a5,a7,-32
    blt a5,zero,.Lprepare_wide_1_35
    srl s8,s8,a5
    mv a5,s8
.Lprepare_wide_1_36:
    bge s6,zero,.Lprepare_wide_1_37
    or a7,a6,a4
    snez a7,a7
    add a5,a7,a5
    neg a4,a4
    snez a7,a6
    neg a5,a5
    sub a4,a4,a7
    neg a6,a6
.Lprepare_wide_1_37:
    srli a7,a6,30
    and a6,a6,t5
    sh2add a7,a4,a7
    sw a6,0(t1)
    addi s6,t1,2047
    srli a4,a4,28
    slli a5,a5,4
    and a7,a7,t5
    or a5,a5,a4
    sw a7,1(s6)
    add a4,t1,t2
    addi t3,t3,8
    sw a5,0(a4)
    addi t4,t4,1
    addi t1,t1,4
    bne t3,a0,.Lprepare_wide_1_25
    addi a2,a2,16
    bltu a2,s0,.Lprepare_wide_1_24
    lw s1,40(sp)
    lw s2,36(sp)
    lw s3,32(sp)
    lw s4,28(sp)
    lw s5,24(sp)
    lw s6,20(sp)
    lw s7,16(sp)
    lw s8,12(sp)
    lw s9,8(sp)
.Lprepare_wide_1_23:
    lw s0,44(sp)
    lw s10,4(sp)
    lw s11,0(sp)
    addi sp,sp,48
    jr ra
.Lprepare_wide_1_27:
    mv a6,s7
    mv a4,s8
    beq a5,zero,.Lprepare_wide_1_36
    or a4,s8,s1
    li a5,0
    j .Lprepare_wide_1_36
.Lprepare_wide_1_31:
    addi a5,a7,-64
    addi a7,a7,-96
    sll a5,s7,a5
    srai a7,a7,31
    and a5,a5,a7
    li a6,0
    li a4,0
    j .Lprepare_wide_1_36
.Lprepare_wide_1_28:
    or s9,s7,s8
    mv a6,s7
    mv a4,s8
    beq s9,zero,.Lprepare_wide_1_36
    addi a7,a7,-1048
    bge a7,zero,.Lprepare_wide_1_30
.Lprepare_wide_1_29:
    ctz a5,s8
    addi a5,a5,32
    bne s7,zero,.Lprepare_wide_1_38
    neg a7,a7
    blt a5,a7,.Lprepare_wide_1_39
.Lprepare_wide_1_40:
    addi a6,a7,-32
    blt a6,zero,.Lprepare_wide_1_41
    srl a6,s8,a6
    li a4,0
.Lprepare_wide_1_34:
    li a5,0
    j .Lprepare_wide_1_36
.Lprepare_wide_1_35:
    slli a5,s8,1
    sub s9,s5,a7
    sll a5,a5,s9
    srl s8,s7,a7
    add s8,a5,s8
    mv a5,s8
    j .Lprepare_wide_1_36
.Lprepare_wide_1_32:
    li a4,31
    sub a4,a4,a7
    srli a5,s7,1
    srl a5,a5,a4
    sll a4,s8,a7
    add a4,a5,a4
    sll a6,s7,a7
    j .Lprepare_wide_1_33
.Lprepare_wide_1_39:
    li a5,1
    sw a5,512(t6)
    li a6,0
    li a4,0
    li a5,0
    j .Lprepare_wide_1_36
.Lprepare_wide_1_38:
    neg a7,a7
    ctz a5,s7
    blt a5,a7,.Lprepare_wide_1_39
    j .Lprepare_wide_1_40
.Lprepare_wide_1_41:
    li a4,31
    sub a4,a4,a7
    slli a5,s8,1
    sll a5,a5,a4
    srl a6,s7,a7
    add a6,a5,a6
    srl a4,s8,a7
    li a5,0
    j .Lprepare_wide_1_36
    .size prepare_wide_0, .-prepare_wide_0
