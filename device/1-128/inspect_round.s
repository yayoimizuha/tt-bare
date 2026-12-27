    .section .text.inspect_round,"ax",@progbits
    .align 2
    .type inspect_round, @function
inspect_round:
    lw a4,12(a0)
    addi sp,sp,-32
    srai a3,a4,31
    sw ra,28(sp)
    li a2,262144
    xor a3,a3,a4
    mv a5,a0
    bltu a3,a2,.Linspect_round_0
    li a3,45056
    li a2,1
    sw a2,392(a3)
.Linspect_round_0:
    lw a6,0(a5)
    lw a2,4(a5)
    lw a3,8(a5)
    sw a4,12(a5)
    mv a0,sp
    sw a4,12(sp)
    sw a6,0(sp)
    sw a2,4(sp)
    sw a3,8(sp)
    call general_round
    lw ra,28(sp)
    addi sp,sp,32
    jr ra
    .size inspect_round, .-inspect_round
