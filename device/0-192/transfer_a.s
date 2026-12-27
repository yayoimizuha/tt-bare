    .section .text.transfer_a,"ax",@progbits
    .align 2
    .globl transfer_a
    .type transfer_a, @function
transfer_a:
    addi sp,sp,-16
    sw s0,8(sp)
    sw ra,12(sp)
    sw s1,4(sp)
    sw s2,0(sp)
    li s0,45056
.Ltransfer_a_0:
    lw a5,0(s0)
    beq a5,zero,.Ltransfer_a_0
    fence rw, rw
    li s1,-5169152
    li a0,0
    lw s2,496(s1)
    call encode_all
    lw a4,496(s1)
    li a5,-1431654400
    sub a4,a4,s2
    sw a4,220(s0)
    lw s2,204(s0)
    addi a5,a5,-1365
    slli s2,s2,1
    lw a4,208(s0)
    mulhu s2,s2,a5
    srli s2,s2,1
    mul s2,s2,a4
    li s0,0
    li s1,45056
.Ltransfer_a_1:
    lw a5,280(s1)
    bltu a5,s0,.Ltransfer_a_1
    fence rw, rw
    lw a5,396(s1)
    li a0,0
    sub a5,s0,a5
    mv a1,s0
    bleu s2,a5,.Ltransfer_a_2
    call distribute
    mv a1,s0
    li a0,0
    call round_worker
    mv a1,s0
    li a0,0
    addi s0,s0,1
    call recompute
    j .Ltransfer_a_1
.Ltransfer_a_2:
    lw ra,12(sp)
    lw s0,8(sp)
    lw s1,4(sp)
    lw s2,0(sp)
    addi sp,sp,16
    jr ra
    .size transfer_a, .-transfer_a
