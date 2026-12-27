    .section .text.inspect_round,"ax",@progbits
    .align 2
    .type inspect_round, @function
inspect_round:
    lw a4,0(a0)
    lw a5,4(a0)
    addi sp,sp,-48
    sw a4,16(sp)
    sw a5,20(sp)
    lw a4,8(a0)
    lw a5,12(a0)
    addi a0,sp,16
    sw s0,40(sp)
    sw a4,24(sp)
    sw a5,28(sp)
    sw a2,12(sp)
    sw a3,8(sp)
    sw ra,44(sp)
    mv s0,a1
    call general_round
    srli a5,a1,20
    andi a5,a5,2047
    addi a6,a5,-2
    li a4,2043
    lw a3,8(sp)
    lw a2,12(sp)
    bgtu a6,a4,.Linspect_round_0
    sub a5,a5,s0
    li a4,1105
    bgt a5,a4,.Linspect_round_1
.Linspect_round_0:
    li a5,12288
    addi a5,a5,-944
    add a2,a2,a5
    slli a2,a2,2
    lw a4,0(a2)
    li a5,1
    sll a5,a5,a3
    or a5,a5,a4
    sw a5,0(a2)
.Linspect_round_1:
    lw ra,44(sp)
    lw s0,40(sp)
    addi sp,sp,48
    jr ra
    .size inspect_round, .-inspect_round
