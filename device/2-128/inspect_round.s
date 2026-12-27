    .section .text.inspect_round,"ax",@progbits
    .align 2
    .type inspect_round, @function
inspect_round:
    addi sp,sp,-32
    lw a2,0(a0)
    lw a3,4(a0)
    lw a4,8(a0)
    lw a5,12(a0)
    mv a0,sp
    sw ra,28(sp)
    sw a2,0(sp)
    sw a3,4(sp)
    sw a4,8(sp)
    sw a5,12(sp)
    call general_round
    lw ra,28(sp)
    addi sp,sp,32
    jr ra
    .size inspect_round, .-inspect_round
